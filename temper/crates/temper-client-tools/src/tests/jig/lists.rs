use crate::tests::fixtures;
use jig_client::{Readout, contract as c};
#[test]
fn a_list_prints_its_rows_then_its_continuation() {
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let call = root.submit(fixtures::TASKS_CALL);
    root.serve(call, fixtures::task_page_with_cursor());
    fixtures::check_golden("tasks_next", &root.answer(call).expect("page answered").stdout);
}
#[test]
fn a_list_json_row_carries_the_first_wait_and_nearest_bound() {
    let argv = fixtures::extended(fixtures::TASKS_CALL, &["--json"]);
    let answer = fixtures::read_answer(argv.as_slice(), fixtures::task_page_with_cursor());
    assert_eq!(answer.status, 0);
    fixtures::unique_keys(&answer.stdout).expect("valid list JSON");
    assert!(
        fixtures::has(
            &answer,
            br#""waits_on":{"party":{"whom":{"person":73},"entries":1,"task":44,"kind":"question"}}"#
        ),
        "{answer:?}"
    );
    assert!(fixtures::has(&answer, super::task_waits::DESCENDANT_JSON));
    assert!(fixtures::has(&answer, br#""nearest":{"at":1792882920000000000,"then":"pass_up","kind":"party"}"#));
    assert!(!fixtures::has(&answer, br#""waits":"#));
    assert!(!fixtures::has(&answer, br#""wait_count":"#));
}
#[test]
fn a_list_json_rows_first_wait_carries_its_deferral() {
    let c::ReadResult::Value(c::ReadValue::Tasks(mut page)) = fixtures::task_page_with_cursor() else {
        panic!("task list page fixture")
    };
    let row = page.live.get_mut(0).expect("one live task line");
    let mut wait = fixtures::question_to_task(row.chip.task);
    wait.deferral = Some(fixtures::budget_deferral(c::DeferUntil::Answer { question: fixtures::BUDGET_QUESTION }));
    row.waits_on = c::WaitsOn::Question { number: fixtures::OWN_QUESTION };
    row.wait = Some(wait);
    row.nearest =
        Some(c::Nearest { at: fixtures::OWN_QUESTION_BOUND, then: c::AtBound::PassUp, kind: c::WaitKind::Question });
    let argv = fixtures::extended(fixtures::TASKS_CALL, &["--json"]);
    let json = fixtures::read_answer(argv.as_slice(), c::ReadResult::Value(c::ReadValue::Tasks(page)));
    assert_eq!(json.status, 0);
    fixtures::unique_keys(&json.stdout).expect("valid list JSON");
    let expected = skein_lib::bytes::concat(&[
        br#""wait":{"task":41,"kind":"question","object":{"question":{"number":228316,"answerer":34}},"since":1795500420000000000,"bound":{"at":1795507620000000000,"then":"pass_up"},"hears":{"task":34},"#,
        fixtures::ANSWER_DEFERRAL_JSON,
        b"}",
    ]);
    assert!(fixtures::has(&json, &expected), "{json:?}");
}
#[test]
fn ended_tasks_use_only_the_ended_group() {
    let (root, call) = fixtures::read_call(fixtures::ENDED_CALL);
    assert_eq!(
        root.reads.get(&call).expect("task query").1,
        c::Read::Tasks {
            query: c::TaskQuery {
                parts: skein_lib::List::with_capacity(0),
                project: Some(fixtures::PROJECT),
                requester: None,
                root: None,
                parent: None,
                label: None,
                phase: Some(c::PhaseClass::Ended),
                executor: None,
                tracked: None,
                work_roots: false,
                order: c::QueryOrder::Number
            },
            live: None,
            ended: Some(fixtures::cursor()),
        }
    );
}
#[test]
fn a_composite_task_prints_one_answer() {
    let (mut root, call) = fixtures::composite();
    fixtures::check_golden("task_composite", &root.answer(call).expect("all parts answered").stdout);
}
#[test]
fn a_composite_task_closes_its_related_watches() {
    let (root, _) = fixtures::composite();
    assert_eq!(root.closed.len(), fixtures::RELATED_WATCHES);
}
#[test]
fn an_inbox_cursor_of_another_group_than_its_kind_exits_1() {
    assert_eq!(
        fixtures::parse(fixtures::WRONG_INBOX_GROUP),
        Err(crate::jig::argv::Usage::Kind { tool: 1, form: 0, argument: 3 })
    );
}

#[test]
fn an_inbox_reads_on_in_needs_while_needs_has_more() {
    let (mut root, call) = fixtures::read_call(fixtures::INBOX_CALL);
    root.serve(call, fixtures::inbox_page(true));
    root.deliver_subject(
        &fixtures::inbox_watch(),
        c::Delivery::Inbox(Box::new(fixtures::inbox_window(fixtures::PAGE_ROWS, 0, true))),
    );
    let printed = root.answer(call).expect("read and window answered");
    fixtures::check_golden("inbox_needs_next", &printed.stdout);
}
#[test]
fn an_empty_inbox_page_says_to_read_on() {
    let answer = fixtures::inbox_answer(0, 0, true);
    assert!(answer.stdout.ends_with(b"none on this page; read on with: inbox --after 011122\n"), "{answer:?}");
}
#[test]
fn an_inbox_cursor_selects_its_group() {
    let (root, call) = fixtures::read_call(fixtures::NEEDS_NEXT_CALL);
    assert_eq!(
        root.reads.get(&call).expect("inbox read").1,
        c::Read::Inbox {
            group: c::InboxReadGroup::Needs,
            project: None,
            kind: None,
            goal: None,
            after: Some(fixtures::cursor())
        }
    );
}

#[test]
fn inbox_prints_what_needs_the_party_then_updates() {
    let printed = fixtures::inbox_answer(fixtures::PAGE_ROWS, fixtures::PAGE_ROWS, false);
    fixtures::check_golden("inbox_both", &printed.stdout);
}
#[test]
fn an_inbox_reads_on_in_updates_once_needs_ends() {
    let printed = fixtures::inbox_answer(fixtures::PAGE_ROWS, fixtures::PAGE_ROWS, true);
    fixtures::check_golden("inbox_updates_next", &printed.stdout);
}
#[test]
fn an_inbox_page_whose_updates_do_not_fit_reads_on_at_the_start_of_updates() {
    let printed = fixtures::inbox_answer(fixtures::FULL_NEEDS, fixtures::PAGE_ROWS, true);
    fixtures::check_golden("inbox_updates_start", &printed.stdout);
}
#[test]
fn an_inbox_group_byte_alone_starts_the_group() {
    let (root, call) = fixtures::read_call(fixtures::UPDATES_START_CALL);
    assert_eq!(
        root.reads.get(&call).expect("updates read").1,
        c::Read::Inbox { group: c::InboxReadGroup::Updates, project: None, kind: None, goal: None, after: None }
    );
}
#[test]
fn a_limited_activity_reads_on_with_its_page_whole() {
    let printed = fixtures::read_answer(fixtures::LIMITED_ACTIVITY_CALL, fixtures::activity_words());
    fixtures::check_golden("activity_limited", &printed.stdout);
}
#[test]
fn a_limited_task_activity_names_its_whole_page() {
    let (mut root, call) = fixtures::read_call(fixtures::LIMITED_TASK_CALL);
    root.serve(call, fixtures::task_result(fixtures::goal(fixtures::TASK, fixtures::waiting_on_me())));
    root.serve(call, fixtures::activity_words());
    fixtures::check_golden("task_limited_activity", &root.answer(call).expect("task answered").stdout);
}

#[test]
fn ended_tasks_keep_their_flag_in_the_continuation() {
    let printed = fixtures::read_answer(fixtures::ENDED_CALL, fixtures::ended_page());
    fixtures::check_golden("tasks_ended_next", &printed.stdout);
}

pub(super) const TRACKED_ENDED: &[&str] = &["task", "list", "--project", "shop", "--tracked", "--ended"];

#[test]
fn an_empty_ended_task_page_says_to_read_on() {
    let answer = fixtures::read_answer(TRACKED_ENDED, fixtures::empty_ended_page(true));
    let last = fixtures::read_answer(TRACKED_ENDED, fixtures::empty_ended_page(false));
    assert_eq!(last.stdout.as_ref(), b"no more\n");
    assert_eq!(answer.status, 0);
    fixtures::check_golden("tasks_ended_empty_next", &answer.stdout);
}

#[test]
fn an_empty_ended_task_page_keeps_its_cursor_and_cut_in_json() {
    let argv = fixtures::extended(TRACKED_ENDED, &["--json"]);
    let answer = fixtures::read_answer(argv.as_slice(), fixtures::empty_ended_page(true));
    assert_eq!(answer.status, 0);
    assert_eq!(
        answer.stdout.as_ref(),
        br#"{"live":[],"live_after":null,"ended":{"rows":{"rows":[],"after":{"value":"1122"},"cut":true}},"read_on":"task list --project shop --tracked --ended --after 1122"}"#,
    );
}

#[test]
fn task_labels_use_jigs_label_numbers() {
    for (word, label) in fixtures::TASK_LABELS {
        let argv = fixtures::extended(fixtures::TASKS_CALL, &["--label", word]);
        let (root, call) = fixtures::read_call(argv.as_slice());
        let c::Read::Tasks { query, .. } = &root.reads.get(&call).expect("task query").1 else { panic!("tasks query") };
        assert_eq!(query.label, Some(*label), "{word}");
    }
}

#[test]
fn a_kept_activity_is_parked_in_text_and_preserved_in_json() {
    for (argv, expected) in [
        (&["task", "activity", "41"][..], b"parked".as_slice()),
        (&["task", "activity", "41", "--json"][..], br#""kept":{"attempt":7,"pending":[]}"#),
    ] {
        let c::ReadResult::Value(c::ReadValue::Activity(mut page)) = fixtures::activity_words() else {
            panic!("activity")
        };
        *page.rows.get_mut(0).expect("row") = c::DecodedActivityLine {
            source: Box::new(c::ActivityLine {
                task: fixtures::TASK,
                position: 1,
                at: skein_lib::Wall::EPOCH,
                line: c::Activity::Kept { attempt: 7, pending: skein_lib::List::with_capacity(0), question: None },
            }),
            decoded: None,
        };
        let printed = fixtures::read_answer(argv, c::ReadResult::Value(c::ReadValue::Activity(page)));
        assert!(skein_lib::bytes::find(&printed.stdout, expected).is_some());
    }
}
#[test]
fn a_met_notice_keeps_its_dependency_and_removal_flag_in_json() {
    let c::ReadResult::Value(c::ReadValue::Activity(mut page)) = fixtures::activity_words() else { panic!("activity") };
    *page.rows.get_mut(0).expect("row") = c::DecodedActivityLine {
        source: Box::new(c::ActivityLine {
            task: fixtures::TASK,
            position: 1,
            at: skein_lib::Wall::EPOCH,
            line: c::Activity::Words {
                message: 2,
                by: c::Requester::Task(12),
                kind: c::MessageKind::Met { dependency: 12, removed: true },
                words: fixtures::act_text(b""),
            },
        }),
        decoded: None,
    };
    let printed = fixtures::read_answer(
        &["task", "activity", "41", "--json"],
        c::ReadResult::Value(c::ReadValue::Activity(page)),
    );
    assert!(skein_lib::bytes::find(&printed.stdout, br#""met":{"dependency":12,"removed":true}"#).is_some());
}

#[test]
fn parent_tasks_keep_the_other_query_keys_and_continuation() {
    let argv = [
        "task",
        "list",
        "--project",
        "3",
        "--label",
        "goal",
        "--tracked",
        "--mine",
        "--ended",
        "--order",
        "priority",
        "--after",
        "1122",
        "--parent",
        "41",
    ];
    let (root, call) = fixtures::read_call(&argv);
    let c::Read::Tasks { query, live, ended } = &root.reads.get(&call).expect("task query").1 else { panic!("tasks") };
    assert_eq!(
        query,
        &c::TaskQuery {
            parts: skein_lib::List::with_capacity(0),
            project: Some(3),
            requester: Some(c::Requester::Person(fixtures::PARTY)),
            root: None,
            parent: Some(41),
            label: Some(jig_client::shapes::GOAL),
            phase: Some(c::PhaseClass::Ended),
            executor: None,
            tracked: Some(true),
            work_roots: false,
            order: c::QueryOrder::Priority,
        }
    );
    assert_eq!((live.as_ref(), ended.as_ref()), (None, Some(&fixtures::cursor())));
    assert_eq!(fixtures::back(&fixtures::call(&argv)), fixtures::owned(&argv));
    for bad in ["x", "-1", "18446744073709551616"] {
        assert_eq!(
            fixtures::parse(&["task", "list", "--project", "3", "--parent", bad]),
            Err(crate::jig::argv::Usage::Kind { tool: 2, form: 0, argument: 7 })
        );
    }
}

#[test]
fn help_tasks_describes_parent() {
    let bytes = fixtures::help(Some(2));
    assert!(skein_lib::bytes::find(&bytes, b"[--parent TASK]").is_some());
    assert!(skein_lib::bytes::find(&bytes, b"Only this task's delegates").is_some());
    assert!(skein_lib::bytes::find(&bytes, b"none on this page; read on with: task list ... --after CURSOR").is_some());
}

fn tree_answer(delegates: bool, folded: bool, json: bool) -> crate::jig::Printed {
    tree_answer_with_style(delegates, folded, json, crate::root::CallStyle::Shell)
}
fn tree_answer_with_style(
    delegates: bool,
    folded: bool,
    json: bool,
    style: crate::root::CallStyle,
) -> crate::jig::Printed {
    use jig_client::{Latest, Watchable};
    use skein_lib::List;
    let argv = ["task", "show", "41", "--tree", "--json"];
    let (mut root, call) = fixtures::read_call_with_style(if json { &argv } else { &argv[..4] }, style);
    let mut task = fixtures::goal(41, c::WaitsOn::Nothing);
    task.chip.title = fixtures::document_text(b"Root");
    let Latest::Jig(c::Delivery::Tree(mut tree)) = fixtures::owner_tree_at(task.chip.clone()) else {
        panic!("owner tree")
    };
    tree.rows = List::with_capacity(2);
    for &number in if delegates { &[42, 43][..] } else { &[] } {
        tree.rows
            .push(c::TreeRow {
                chip: {
                    let mut chip = fixtures::goal(number, c::WaitsOn::Nothing).chip;
                    chip.title = fixtures::document_text(b"Delegate");
                    chip
                },
                parent: 41,
                depth: 1,
                proposals: List::with_capacity(0),
                spent: 0,
                dependencies: List::with_capacity(0),
                cut: false,
            })
            .expect("tree row");
    }
    tree.folded = List::with_capacity(3);
    // Independent parents contribute to the total; a repeated parent gets one read-on call.
    let folds = [(41, 1, 1), (42, 0, 1), (42, 0, 0)];
    let folds = if delegates { folds.as_slice() } else { &folds[..1] };
    for &(parent, waiting, running) in if json { &[] } else { folds } {
        tree.folded
            .push(c::TreeFold {
                parent,
                phases: c::PhaseCounts {
                    waiting: if folded { waiting } else { 0 },
                    running: if folded { running } else { 0 },
                    ..c::PhaseCounts::ZERO
                },
                held_below: 0,
            })
            .expect("fold");
    }
    root.serve(call, fixtures::task_result(task));
    root.deliver_subject(
        &Watchable::Jig(c::Subject::Tree { task: 41, window: crate::limits::ROWS }),
        c::Delivery::Tree(tree),
    );
    root.answer(call).expect("tree answer")
}

#[test]
fn a_tree_says_what_is_folded_and_how_to_read_on() {
    let answer = tree_answer(true, true, false);
    let start = skein_lib::bytes::find(&answer.stdout, b"tree:\n").expect("tree").checked_add(6).expect("tree start");
    let tree = answer.stdout.get(start..).expect("tree text");
    let end = skein_lib::bytes::find(tree, b"digest:").expect("digest");
    fixtures::check_golden("task_tree_cut", tree.get(..end).expect("tree rows"));
}

#[test]
fn each_folded_parent_gives_one_mcp_task_list_call() {
    const FOLDED_PARENTS: usize = 2;
    let answer = tree_answer_with_style(true, true, false, crate::root::CallStyle::Mcp);
    for call in [
        br#"read {"tool":"task list","arguments":{"project":1,"parent":41}}"#.as_slice(),
        br#"read {"tool":"task list","arguments":{"project":1,"parent":42}}"#.as_slice(),
    ] {
        assert!(fixtures::has(&answer, call), "{answer:?}");
    }
    super::mcp_calls::assert_printed_reads(&answer.stdout, FOLDED_PARENTS);
}

#[test]
fn a_tree_with_only_folded_delegates_says_to_read_on() {
    let answer = tree_answer(false, true, false);
    assert!(fixtures::has(&answer, b"\nnone on this page; read on with: task list --project 1 --parent 41\n"));
}

#[test]
fn a_tree_with_nothing_folded_has_no_cut_line() {
    assert!(skein_lib::bytes::find(&tree_answer(true, false, false).stdout, b"cut:").is_none());
}

#[test]
fn task_tree_json_names_a_complete_unfolded_page() {
    let printed = tree_answer(true, false, true);
    assert_eq!(printed.status, 0);
    assert!(skein_lib::bytes::find(&printed.stdout, br#""folded":[]"#).is_some());
    assert!(skein_lib::bytes::find(&printed.stdout, br#""more":false"#).is_some());
}

#[test]
fn an_activity_page_cut_before_its_first_row_reads_on() {
    let printed = fixtures::read_answer(&["task", "activity", "41"], empty_cut_activity());
    assert!(printed.stdout.ends_with(b"none on this page; read on with: task activity 41 --before 1122\n"));
    fixtures::check_golden("activity_empty_cut", &printed.stdout);
    let printed = fixtures::read_answer(&["task", "activity", "41", "--json"], empty_cut_activity());
    for field in
        [br#""cut":true"#.as_slice(), br#""before":{"value":"1122"}"#, br#""read_on":"task activity 41 --before 1122""#]
    {
        assert!(skein_lib::bytes::find(&printed.stdout, field).is_some());
    }
}

#[test]
fn inbox_questions_print_words_and_calls_within_and_past_the_text_bound() {
    for (words, engine_cut, cut) in [
        (Box::<[u8]>::from(b"The plan continues".as_slice()), false, false),
        (Box::<[u8]>::from(b"The plan continues".as_slice()), true, true),
        (
            "é".repeat(usize::try_from(crate::limits::TEXT).expect("text bound")).into_bytes().into_boxed_slice(),
            false,
            true,
        ),
    ] {
        for json in [false, true] {
            let argv: &[&str] =
                if json { &["inbox", "--kind", "questions", "--json"] } else { &["inbox", "--kind", "questions"] };
            let (mut root, call) = fixtures::read_call(argv);
            root.serve(call, fixtures::inbox_rows(c::InboxReadGroup::Needs, 1, false));
            let task = fixtures::goal(fixtures::TASK, c::WaitsOn::Nothing);
            let mut text = c::DocumentText::complete(c::Text::new(words.clone(), u32::MAX).expect("words"));
            text.cut = engine_cut;
            root.serve(
                call,
                c::ReadResult::Value(c::ReadValue::Question(Box::new(c::Question {
                    task: task.chip,
                    message: 2,
                    from: Some(c::Requester::Task(42)),
                    words: text,
                    since: skein_lib::Wall::EPOCH,
                    acts: skein_lib::List::with_capacity(0),
                    ending: None,
                }))),
            );
            let answer = root.answer(call).expect("question printed");
            assert_eq!(answer.status, 0);
            #[expect(
                clippy::disallowed_methods,
                reason = "this test validates the renderer cuts output at a UTF-8 boundary"
            )]
            let printed = core::str::from_utf8(&answer.stdout).expect("cut at a character");
            if json {
                assert_eq!(printed.contains("\"cut\":true"), engine_cut);
                assert_eq!(printed.contains("temper ctl DIR task activity 41"), engine_cut);
                assert!(!printed.contains("answer: "), "{printed}");
            } else {
                assert_eq!(printed.contains(" (cut)\n"), cut, "{printed}");
                assert_eq!(printed.contains("read whole: temper ctl DIR task activity 41\n"), cut, "{printed}");
                assert!(printed.contains("answer: temper ctl DIR task answer 41 2 TEXT\n"), "{printed}");
                if !cut || engine_cut {
                    assert!(printed.contains("The plan continues"), "{printed}");
                } else {
                    let shown = printed.lines().nth(1).expect("question words").strip_suffix(" (cut)").expect("cut");
                    assert!(words.starts_with(shown.as_bytes()));
                    assert_ne!(shown, "");
                    assert!(shown.len() < words.len());
                }
            }
        }
    }
}

#[test]
fn question_json_keeps_its_inbox_identity_and_its_plan_in_task_activity() {
    use serde_json::Value;
    let plan = b"Add CSV output while preserving the table. Shall I go ahead?";
    let argv = &["inbox", "--kind", "questions", "--json"];
    for count in [1, 0] {
        let (mut root, call) = fixtures::read_call(argv);
        let c::ReadResult::Value(c::ReadValue::Inbox(mut page)) =
            fixtures::inbox_rows(c::InboxReadGroup::Needs, count, false)
        else {
            panic!("questions page")
        };
        let task = fixtures::goal(fixtures::TASK, c::WaitsOn::Nothing);
        if let Some(row) = page.rows.get_mut(0) {
            row.task = c::TaskLink::Live(task.chip.clone());
        }
        root.serve(call, c::ReadResult::Value(c::ReadValue::Inbox(page)));
        if count == 1 {
            root.serve(
                call,
                c::ReadResult::Value(c::ReadValue::Question(Box::new(c::Question {
                    task: task.chip,
                    message: 2,
                    from: Some(c::Requester::Task(42)),
                    words: fixtures::document_text(plan),
                    since: skein_lib::Wall::EPOCH,
                    acts: skein_lib::List::with_capacity(0),
                    ending: None,
                }))),
            );
        }
        let printed = root.answer(call).expect("questions printed");
        assert_eq!(printed.status, 0);
        let value: Value = serde_json::from_slice(&printed.stdout).expect("inbox JSON");
        let rows = value["needs"]["rows"].as_array().expect("questions array, even when empty");
        assert_eq!(rows.len(), usize::try_from(count).expect("at most one row"));
        if let [row] = rows.as_slice() {
            assert_eq!(row["task"]["live"]["task"], fixtures::TASK);
            assert_eq!(row["object"]["question"]["message"].as_u64(), Some(2));
        }
        assert!(root.reads.is_empty(), "no repeated inbox read");
    }

    let (mut root, call) = fixtures::read_call(&["task", "show", "41", "--activity", "32", "--json"]);
    root.serve(call, fixtures::task_result(fixtures::goal(fixtures::TASK, fixtures::waiting_on_me())));
    let mut rows = skein_lib::List::with_capacity(1);
    rows.push(crate::tests::documents::line(
        1,
        skein_lib::Wall::EPOCH,
        c::Activity::Words {
            message: 2,
            by: c::Requester::Task(42),
            kind: c::MessageKind::QuestionOwed,
            words: c::Text::new(plan.as_slice().into(), 128).expect("plan fits"),
        },
    ))
    .expect("one activity row");
    root.serve(
        call,
        c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
            cut: false,
            rows,
            before: None,
            after: None,
        }))),
    );
    let printed = root.answer(call).expect("activity printed");
    assert_eq!(printed.status, 0);
    assert!(fixtures::has(&printed, plan), "the activity JSON includes the whole plan");
    assert!(root.reads.is_empty(), "no repeated activity read");
}

#[test]
fn an_inbox_answer_is_acknowledged_in_task_activity() {
    for argv in [fixtures::ACTIVITY_CALL, fixtures::LIMITED_TASK_CALL] {
        let (mut root, call) = fixtures::read_call(argv);
        if argv == fixtures::LIMITED_TASK_CALL {
            root.serve(call, fixtures::task_result(fixtures::goal(fixtures::TASK, fixtures::waiting_on_me())));
        }
        root.serve(call, fixtures::answered_question());
        let answer = root.answer(call).expect("activity answered");
        assert_eq!(answer.status, 0);
        assert!(
            skein_lib::bytes::find(&answer.stdout, b"10 \xc2\xb7 You answered question 2 in your inbox\n").is_some()
        );
    }
}

fn proposal_page() -> c::ReadResult {
    let mut rows = skein_lib::List::with_capacity(2);
    for key in [
        c::ProposalKey { proposer: c::Proposer::Task(41), number: 8 },
        c::ProposalKey { proposer: c::Proposer::Party(73), number: 17 },
    ] {
        rows.push(crate::tests::documents::entry(
            c::ObjectKey::Proposal(key),
            fixtures::PROJECT,
            0,
            skein_lib::Wall::EPOCH,
            None,
        ))
        .expect("two proposal rows");
    }
    c::ReadResult::Value(c::ReadValue::Inbox(Box::new(c::InboxPage {
        cut: false,
        rows,
        before: None,
        after: Some(fixtures::cursor()),
        selection: None,
    })))
}

fn proposal_result(reason: &[u8]) -> c::ReadResult {
    let c::ReadValue::Proposal(mut proposal) = fixtures::proposal(c::Proposer::Task(41), &[]) else {
        panic!("proposal fixture")
    };
    proposal.key.number = 8;
    proposal.reason = fixtures::document_text(reason);
    c::ReadResult::Value(c::ReadValue::Proposal(proposal))
}

#[test]
fn long_inbox_proposal_titles_keep_utf8_row_keys_and_the_continuation_within_the_output_bound() {
    let (mut root, call) = fixtures::read_call(&["inbox", "--kind", "proposals"]);
    root.limits.tools.text = 256;
    let limit = root.limits.tools.text;
    let mut reason = "λ".repeat(usize::try_from(limit).expect("text bound"));
    reason.push_str("\nReview details");
    root.serve(call, proposal_page());
    root.serve(call, proposal_result(reason.as_bytes()));
    root.serve(call, c::ReadResult::None(c::ReadNone::Unknown));
    let answer = root.answer(call).expect("bounded inbox");
    assert_eq!(answer.status, 0);
    assert!(answer.stdout.len() <= usize::try_from(limit).expect("text bound"));
    #[expect(clippy::disallowed_methods, reason = "this test validates the title cuts at a UTF-8 boundary")]
    let printed = core::str::from_utf8(&answer.stdout).expect("title cuts at a character");
    assert!(printed.starts_with("t41/8 · proposal · λ"), "{printed}");
    assert!(printed.contains("\np73/17 · proposal · since 1970-01-01 00:00 UTC\n"), "{printed}");
    assert!(printed.contains("inbox --kind proposals --after 001122"), "{printed}");
    assert!(printed.contains("bytes left"), "{printed}");
    assert!(!printed.contains("Review details"));
}

#[test]
fn inbox_proposal_titles_are_serial_and_unavailable_documents_keep_their_rows() {
    for unavailable in [
        Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)),
        Readout::Limit,
        Readout::Jig(c::ReadResult::Value(fixtures::proposal(c::Proposer::Task(99), &[]))),
    ] {
        let (mut root, call) = fixtures::read_call(&["inbox", "--kind", "proposals"]);
        root.serve(call, proposal_page());
        let key = c::ProposalKey { proposer: c::Proposer::Task(41), number: 8 };
        assert_eq!(root.reads.get(&call).expect("first detail").1, c::Read::Proposal { proposal: key });
        if let Some(reads) = root.extra_reads.get(&call) {
            assert!(reads.is_empty(), "one detail at a time");
        }
        root.serve(call, proposal_result(b"Give chats more time\nThe review follows"));
        let second = c::ProposalKey { proposer: c::Proposer::Party(73), number: 17 };
        assert_eq!(root.reads.get(&call).expect("second detail").1, c::Read::Proposal { proposal: second });
        root.serve_readout(call, unavailable);
        let answer = root.answer(call).expect("unavailable detail finishes the inbox");
        assert_eq!(answer.status, 0);
        assert!(
            answer.stdout.starts_with(
                concat!(
                    "t41/8 · proposal · Give chats more time · since 1970-01-01 00:00 UTC\n",
                    "p73/17 · proposal · since 1970-01-01 00:00 UTC\n",
                )
                .as_bytes()
            ),
            "{answer:?}"
        );
        assert!(skein_lib::bytes::find(&answer.stdout, b"The review follows").is_none());
        assert!(skein_lib::bytes::find(&answer.stdout, b"inbox --kind proposals --after 001122").is_some());
    }
}

#[test]
fn inbox_prints_the_question_a_chat_card_asks_about() {
    use skein_lib::{List, Wall};
    use temper_client_protocol_wire::v1 as w;
    use temper_fixtures::client_documents as documents;

    let (mut root, call) = fixtures::read_call(&["inbox", "--kind", "person-tasks"]);
    let row = documents::entry(c::ObjectKey::PersonTask(815), fixtures::PROJECT, 1, Wall::EPOCH, None);
    let page = c::InboxPage {
        rows: List::from_boxed(Box::new([row.clone()])),
        before: None,
        after: None,
        cut: false,
        selection: None,
    };
    root.serve(call, c::ReadResult::Value(c::ReadValue::Inbox(Box::new(page))));
    let mut watched = row;
    watched.parts = List::from_boxed(Box::new([documents::need_part(&w::NeedPart {
        requester: None,
        milestone: None,
        goal: None,
        path: List::with_capacity(0),
        card: Some(w::NeedCard {
            asker: 811,
            question: 7,
            reach: w::Reach {
                kind: w::ReachKind::Dependency,
                class: w::ReachClass::Ask,
                reason: w::ReachReason::Kind,
                under: 0,
                sets: 0,
                matched: 0,
                dial: w::ReachDial::AsSet,
                words: Box::default(),
            },
        }),
    })]));
    root.deliver_subject(
        &jig_client::Watchable::Jig(c::Subject::Inbox {
            window: crate::limits::ROWS,
            project: None,
            parts: temper_client_domain_forge::parts::need_asks(),
        }),
        c::Delivery::Inbox(Box::new(documents::inbox(
            List::from_boxed(Box::new([watched])),
            1,
            c::Count { value: 0, limited: false },
            0,
            false,
        ))),
    );
    let answer = root.answer(call).expect("inbox with parts");
    assert_eq!(answer.status, 0);
    assert!(answer.stdout.ends_with(b"  asks about task 811's question 7\nno more\n"), "{answer:?}");
}

#[test]
fn a_cut_activity_page_prints_the_same_mcp_read_in_both_forms() {
    const CALL_COUNT: usize = 1;
    const CALL: &str = r#"read {"tool":"task activity","arguments":{"task":41,"before":"1122"}}"#;
    for json in [false, true] {
        let argv = fixtures::extended(fixtures::ACTIVITY_CALL, if json { &["--json"] } else { &[] });
        let (mut root, call) = fixtures::read_call_with_style(argv.as_slice(), crate::root::CallStyle::Mcp);
        root.serve(call, empty_cut_activity());
        let answer = root.answer(call).expect("activity answered");
        if json {
            let record: serde_json::Value = serde_json::from_slice(&answer.stdout).expect("activity record");
            assert_eq!(record["read_on"], CALL);
        } else {
            let expected = fixtures::appended(b"none on this page; read on with: ", CALL.as_bytes());
            assert!(fixtures::has(&answer, &expected));
        }
        let sources = if json { 0 } else { 2 }; // The activity's text also links its brief and instructions.
        super::mcp_calls::assert_printed_calls(&answer.stdout, CALL_COUNT.checked_add(sources).expect("fixture calls"));
    }
}

fn empty_cut_activity() -> c::ReadResult {
    let c::ReadResult::Value(c::ReadValue::Activity(mut page)) = fixtures::activity_words() else { panic!("activity") };
    page.rows = skein_lib::List::with_capacity(0);
    page.cut = true;
    page.before = Some(fixtures::cursor());
    c::ReadResult::Value(c::ReadValue::Activity(page))
}
