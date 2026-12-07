//! Standing roles fill a template, join their notes and answer talks.
use crate::tests::fixtures as f;
use jig_client::contract as c;
use skein_lib::{Duration, List, Wall};

const TALK: &[&str] = &["role", "talk", "41", "From now on, label flaky tests.", "--key", "talk"];
// The words, reply and park in settings_conversation.
const MESSAGE: u64 = 24;
const REPLY: u64 = 26;
const PARKED: u64 = 27;

fn started_talk(root: &mut f::Harness, argv: &[&str], task: c::Task) -> u32 {
    let call = root.submit(argv);
    root.serve(call, f::task_result(task));
    call
}

fn said(root: &mut f::Harness, call: u32, message: u64) {
    root.done(call, c::Outcome::Document(c::DocumentOutcome::Said { task: f::TASK, message }));
}

fn met_talk(root: &mut f::Harness, message: u64, through: u64, json: bool) -> u32 {
    let argv = f::extended(TALK, if json { &["--json"] } else { &[] });
    let mut task = f::parked_task();
    let call = started_talk(root, argv.as_slice(), task.clone());
    said(root, call, message);
    task.activity = through;
    root.final_delivery(call, task);
    call
}

fn activity(rows: List<c::DecodedActivityLine>, before: Option<c::Cursor>) -> c::ReadResult {
    c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage { rows, before, after: None, cut: false })))
}

fn settings_activity(payloads: bool, read: Option<u64>) -> c::ReadResult {
    let c::ReadResult::Value(c::ReadValue::Activity(mut page)) = f::settings_conversation(payloads) else {
        panic!("activity")
    };
    for row in page.rows.iter_mut() {
        if row.source.position == REPLY
            && let c::Activity::Turn { read: committed, .. } = &mut row.source.line
            && let Some(archive) = &mut row.decoded
            && let c::TurnRead::Decoded(turn) = &mut archive.turn
        {
            *committed = read;
            archive.read = read;
            turn.read_through = read;
        }
    }
    c::ReadResult::Value(c::ReadValue::Activity(page))
}

#[test]
fn role_talk_waits_while_parked_words_are_still_unseen() {
    let mut root = f::signed_in(f::PARTY);
    let mut task = f::parked_task();
    let call = started_talk(&mut root, TALK, task.clone());
    said(&mut root, call, MESSAGE);

    task.unread = f::reply_wait_words(c::Requester::Person(f::PARTY), false);
    root.final_delivery(call, task.clone());
    assert!(root.answer(call).is_none());
    assert!(!root.reads.contains_key(&call), "a stale park must not read activity");
    let c::Delivery::Task(writing) = f::writing_chat() else { panic!("writing task") };
    root.final_delivery(call, *writing);
    assert!(root.answer(call).is_none());
    assert!(!root.reads.contains_key(&call), "a writing role must not read activity");

    task.activity = PARKED;
    task.unread.clear();
    root.final_delivery(call, task);
    assert_eq!(root.reads.get(&call).unwrap().1, c::Read::Activity { task: f::TASK, before: None, thinking: false });
    root.serve(call, settings_activity(false, Some(MESSAGE)));
    let printed = root.answer(call).expect("reply");
    assert_eq!(printed.status, 0, "{printed:?}");
    assert_eq!(printed.stdout.as_ref(), b"Proposal 2 is ready for review.\n");
}

#[test]
fn role_talk_waits_then_prints_only_the_new_turns_across_pages() {
    for json in [false, true] {
        // Each page fits, but seeking the words displaces the three newer rows.
        const OLDER_ROWS: u32 = 7;
        const NEWEST_ROWS: u32 = 3;
        const LATER_MESSAGE: u64 = 25;
        const LATER_REPLY: u64 = 30;
        let mut root = f::signed_in(f::PARTY);
        root.limits.tools.rows = OLDER_ROWS;
        let argv = f::extended(TALK, if json { &["--json"] } else { &[] });
        let call = started_talk(&mut root, argv.as_slice(), f::goal(f::TASK, c::WaitsOn::Nothing));
        assert_eq!(
            f::act_ask(&root, call),
            &c::Ask::Talk {
                project: f::PROJECT,
                task: 41,
                words: c::Text::new(b"From now on, label flaky tests.".as_slice().into(), crate::limits::TEXT).unwrap()
            }
        );
        assert_eq!(root.sent_name(call), Some(f::named("talk")));
        said(&mut root, call, MESSAGE);
        let mut task = f::parked_task();
        task.activity = LATER_REPLY;
        root.final_delivery(call, task);
        assert!(root.answer(call).is_none(), "must read the committed reply");
        let mut newest = List::with_capacity(NEWEST_ROWS);
        let mut older = List::with_capacity(OLDER_ROWS);
        let c::ReadResult::Value(c::ReadValue::Activity(page)) = settings_activity(true, Some(MESSAGE)) else {
            panic!("activity")
        };
        for mut row in page.rows.into_boxed() {
            if row.source.position == PARKED {
                row = talk_words(PARKED, LATER_MESSAGE);
            } else if row.source.position == LATER_REPLY {
                row = talk_turn(LATER_REPLY, 2, Some(LATER_MESSAGE), b"A later reply");
            }
            if row.source.position == REPLY
                && let Some(turn) = &mut row.decoded
                && let c::TurnRead::Decoded(turn) = &mut turn.turn
            {
                for message in turn.messages.iter_mut() {
                    for block in message.blocks.iter_mut() {
                        if let c::Block::Text(text) = block {
                            *text =
                                c::Text::new(b"Add it to my rules?".as_slice().into(), crate::limits::TEXT).unwrap();
                        }
                    }
                }
            }
            if row.source.position > PARKED {
                newest.push(row).unwrap();
            } else {
                older.push(row).unwrap();
            }
        }
        root.serve(call, activity(newest.clone(), Some(f::cursor())));
        assert!(root.answer(call).is_none(), "read back to the admitted words");
        root.serve(call, activity(older, None));
        assert_eq!(
            root.reads.get(&call).unwrap().1,
            c::Read::ActivityBeside { task: f::TASK, position: PARKED, side: c::Side::Later, thinking: false },
        );
        root.serve(call, activity(newest, None));
        let printed = root.answer(call).expect("reply");
        assert_eq!(printed.status, 0, "{printed:?}");
        let expected = b"Add it to my rules?\nProposal 2 was accepted and made revision 2.\n";
        if json {
            f::unique_keys(&printed.stdout).unwrap();
            assert!(f::has(&printed, br#""met":true"#));
            assert!(f::has(&printed, b"Add it to my rules?"));
        } else {
            assert_eq!(printed.stdout.as_ref(), expected);
        }
        assert!(!f::has(&printed, f::CONVERSATION_WORDS[0]));
        assert!(!f::has(&printed, b"settings_read"));
        assert!(!f::has(&printed, b"A later reply"));
    }
}

const FIRST_MESSAGE: u64 = 31;
const SECOND_MESSAGE: u64 = 35;
// The met delivery includes A–E; F is committed before the activity read returns.
const MET_THROUGH: u64 = 46;

fn talk_words(position: u64, message: u64) -> c::DecodedActivityLine {
    let mut row = temper_fixtures::client_documents::line(
        position,
        Wall::EPOCH,
        c::Activity::Words {
            message,
            by: c::Requester::Person(f::PARTY),
            kind: c::MessageKind::Words,
            words: c::Text::new(b"Tell me more".as_slice().into(), crate::limits::TEXT).unwrap(),
        },
    );
    row.source.task = f::TASK;
    row
}

fn talk_turn(position: u64, number: u32, read: Option<u64>, text: &[u8]) -> c::DecodedActivityLine {
    let mut blocks = List::with_capacity(f::TURN_BLOCKS);
    blocks.push(c::Block::Text(c::Text::new(text.into(), crate::limits::TEXT).unwrap())).unwrap();
    let c::ReadResult::Value(c::ReadValue::Turn(archive)) = f::turn_blocks(blocks) else { panic!("archive") };
    let c::TurnRead::Decoded(mut decoded) = archive.turn else { panic!("decoded turn") };
    decoded.read_through = read;
    let mut row = temper_fixtures::client_documents::turn(
        position,
        Wall::EPOCH,
        c::TurnName { attempt: f::ATTEMPT, number },
        c::TurnRead::Decoded(decoded),
    );
    row.source.task = f::TASK;
    row.decoded.as_mut().unwrap().task = f::TASK;
    row
}

fn overlapping_replies() -> c::ReadResult {
    activity(
        List::from_boxed(Box::new([
            talk_words(40, FIRST_MESSAGE),
            talk_turn(41, 1, Some(FIRST_MESSAGE), b"A"),
            talk_words(42, SECOND_MESSAGE),
            talk_turn(43, 2, Some(FIRST_MESSAGE), b"B"),
            talk_turn(44, 3, None, b"C"),
            talk_turn(45, 4, Some(SECOND_MESSAGE), b"D"),
            talk_turn(MET_THROUGH, 5, None, b"E"),
            talk_turn(47, 6, None, b"F"),
        ])),
        None,
    )
}

#[test]
fn role_talk_prints_only_its_own_reply_and_continuations() {
    for (message, text, json_text) in [
        (FIRST_MESSAGE, b"A\nB\nC\n".as_slice(), br#"{"reply":"A\nB\nC\n","met":true}"#.as_slice()),
        (SECOND_MESSAGE, b"D\nE\n".as_slice(), br#"{"reply":"D\nE\n","met":true}"#.as_slice()),
    ] {
        for (json, expected) in [(false, text), (true, json_text)] {
            let mut root = f::signed_in(f::PARTY);
            let call = met_talk(&mut root, message, MET_THROUGH, json);
            root.serve(call, overlapping_replies());
            let printed = root.answer(call).expect("reply");
            assert_eq!(printed.status, 0, "{printed:?}");
            assert_eq!(printed.stdout.as_ref(), expected, "message {message}, JSON={json}");
        }
    }
}

#[test]
fn role_talk_names_words_missing_from_its_activity() {
    const MISSING_MESSAGE: u64 = 23;
    let mut root = f::signed_in(f::PARTY);
    let call = met_talk(&mut root, MISSING_MESSAGE, MET_THROUGH, false);
    root.serve(call, overlapping_replies());
    let printed = root.answer(call).expect("missing words");
    assert_eq!(printed.status, 1, "{printed:?}");
    assert_eq!(printed.stderr.as_ref(), b"talk words not found in activity\n");
}

#[test]
fn role_talk_refuses_a_reply_past_the_result_limit() {
    // Even one continuation line for a text part exceeds this result bound.
    const RESULT_BYTES: u64 = 1;
    let mut root = f::signed_in(f::PARTY);
    let call = met_talk(&mut root, SECOND_MESSAGE, MET_THROUGH, false);
    root.limits.tools.result_bytes = RESULT_BYTES;
    root.serve(call, overlapping_replies());
    let printed = root.answer(call).expect("result limit");
    assert_eq!(printed.status, 1, "{printed:?}");
    assert_eq!(printed.stderr.as_ref(), b"result limit\n");
}

#[test]
fn role_talk_prints_its_reply_with_a_pending_settings_proposal() {
    const DEPLOYMENT_OWNER: c::Whom = c::Whom::Role { project: 0, role: 0 };
    // The second run's start in settings_conversation.
    const STARTED: u64 = 25;
    let mut root = f::signed_in(f::PARTY);
    let mut role = f::parked_task();
    role.flags.ended_by = c::EndedBy::Standing;
    role.flags.conversation = false;
    let call = started_talk(&mut root, TALK, role.clone());
    said(&mut root, call, MESSAGE);

    let mut writing = f::chat_at(f::TASK, c::RunStage::Running { attempt: 2 }, Some(c::ChipWork::Writing));
    let running = f::task_in(&mut writing);
    running.flags = role.flags;
    running.activity = STARTED;
    running.waits_on =
        c::WaitsOn::Party { whom: DEPLOYMENT_OWNER, task: f::TASK, kind: c::WaitedFor::Proposal, entries: f::ONE_NEED };
    role.waits_on = running.waits_on.clone();
    role.activity = PARKED;

    root.final_delivery(call, running.clone());
    assert!(!root.reads.contains_key(&call), "a pending proposal does not finish a writing role's talk turn");
    root.final_delivery(call, role);
    root.serve(call, settings_activity(false, Some(MESSAGE)));
    let printed = root.answer(call).expect("parked role replied");
    assert_eq!(printed.status, 0, "{printed:?}");
    assert_eq!(printed.stdout.as_ref(), b"Proposal 2 is ready for review.\n");
}

#[test]
fn role_talk_and_leave_name_their_refusals_and_leave_success() {
    for (leave, refusal, expected) in [
        (false, Some(c::Refusal::NotOffered), b"not a standing role\n".as_slice()),
        (false, Some(c::Refusal::Taken { by: 74 }), b"talking with party 74\n"),
        (true, Some(c::Refusal::NotWaiting), b"no talk to leave\n"),
        (true, None, b"left: task 41\n"),
    ] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(if leave { &["role", "talk", "41", "--leave", "--key", "left"] } else { TALK });
        root.serve(call, f::task_result(f::goal(f::TASK, c::WaitsOn::Nothing)));
        if leave {
            assert_eq!(f::act_ask(&root, call), &c::Ask::Leave { project: f::PROJECT, task: 41 });
        }
        if let Some(refusal) = &refusal {
            root.answered(call, c::Answer::Refused { refusal: refusal.clone(), at: None });
        } else {
            root.done(call, c::Outcome::Document(c::DocumentOutcome::Left { task: 41 }));
        }
        let printed = root.answer(call).unwrap();
        assert_eq!(printed.status, if refusal.is_some() { 2 } else { 0 }, "{printed:?}");
        assert_eq!(if refusal.is_some() { printed.stderr.as_ref() } else { printed.stdout.as_ref() }, expected);
    }
}

#[test]
fn role_talk_timeout_hold_or_end_prints_what_came_and_exits_three() {
    for stop in [None, Some(c::Phase::Held), Some(c::Phase::Ended)] {
        for (read, expected) in [(None, b"".as_slice()), (Some(MESSAGE), b"Proposal 2 is ready for review.\n")] {
            let mut root = f::signed_in(f::PARTY);
            let argv = f::extended(TALK, &["--timeout", "1s"]);
            let call = started_talk(&mut root, argv.as_slice(), f::goal(f::TASK, c::WaitsOn::Nothing));
            said(&mut root, call, MESSAGE);
            let c::Delivery::Task(mut task) = f::writing_chat() else { panic!("task") };
            task.activity = PARKED;
            if let Some(phase) = stop {
                task.chip.phase = phase;
            }
            root.final_delivery(call, *task);
            if stop.is_none() {
                assert!(root.answer(call).is_none());
                root.serving = Some(call);
                root.now = skein_lib::Time::ZERO.checked_add(Duration::from_secs(1)).unwrap();
                root.fire();
                root.serving = None;
            }
            root.serve(call, settings_activity(true, read));
            let printed = root.answer(call).unwrap();
            assert_eq!(printed.status, 3, "{printed:?}");
            assert_eq!(printed.stdout.as_ref(), expected, "{stop:?}, {read:?}");
        }
    }
}

#[test]
fn role_talk_requires_words_or_leave_and_help_lists_both() {
    for argv in [
        &["role", "talk", "41", "--key", "k"][..],
        &["role", "talk", "41", "words", "--leave", "--key", "k"],
        &["role", "talk", "41", "words", "--timeout", "3601s", "--key", "k"],
    ] {
        assert!(f::parse(argv).is_err(), "{argv:?}");
    }
    for argv in [TALK, &["role", "talk", "41", "--leave", "--key", "k"]] {
        assert_eq!(f::printed(&f::call(argv)), f::parse(argv).unwrap());
    }
    let help = f::help(Some(crate::jig::rows::ROLE_TALK_AT));
    for form in [b"role talk TASK TEXT".as_slice(), b"role talk TASK --leave"] {
        assert!(skein_lib::bytes::find(&help, form).is_some(), "{help:?}");
    }
}

#[test]
fn role_show_reads_the_whole_report_and_names_an_open_talk() {
    let body = "Landed tests; chose focused checks; waiting on CI; spent 2.\n".repeat(1800);
    for json in [false, true] {
        for written in [false, true] {
            let mut root = f::signed_in(f::PARTY);
            let argv = f::extended(&["role", "show", "41", "--report"], if json { &["--json"] } else { &[] });
            let call = root.submit(argv.as_slice());
            let mut task = f::goal(f::TASK, c::WaitsOn::Nothing);
            if written {
                task.talk = Some(c::Talk { party: f::PARTY, opened: Wall::EPOCH, last: Wall::EPOCH });
            }
            root.serve(call, f::task_result(task));
            assert_note(&root, call, 41, b"report");
            let notes = [(9, b"Later report".as_slice()), (2, body.as_bytes())];
            root.serve(call, described_notes(b"report", if written { &notes } else { &[] }));
            let printed = root.answer(call).unwrap();
            assert_eq!(printed.status, 0, "{printed:?}");
            if json {
                f::unique_keys(&printed.stdout).unwrap();
                assert!(f::has(
                    &printed,
                    if written {
                        br#""report":{"number":2,"revision":4,"written":0,"body":"#
                    } else {
                        br#""report":null"#
                    }
                ));
            } else if written {
                assert!(f::has(&printed, b"talking with you since 1970-01-01 00:00 UTC\nreport: note 2 revision 4 written 1970-01-01 00:00 UTC\n"));
                assert!(printed.stdout.ends_with(body.as_bytes()));
            } else {
                assert!(printed.stdout.ends_with(b"no report yet\n"));
                assert!(!f::has(&printed, b"talking with"));
            }
        }
    }
}

pub(super) const START: &[&str] =
    &["role", "start", "--project", "2", "--budget", "0.50", "Owns the tests", "--key", "k"];
const STOCK_CADENCE: c::Cadence = c::Cadence {
    anchor: Wall::from_nanos(1_796_623_200_000_000_000), // 2026-12-07 06:00 UTC
    period: Duration::from_secs(604_800),                // 7 days
};
pub(super) fn me() -> c::Me {
    let mut me = f::chat_me(100);
    let project = me.projects.get_mut(0).unwrap();
    project.project = 2;
    let template = project.templates.get_mut(0).unwrap();
    template.number = 7;
    template.cadence = Some(STOCK_CADENCE);
    template.executor = c::TemplateExecutor::Chosen;
    template.budget = c::TemplateBudget::Given;
    template.deadline = c::TemplateDeadline::None;
    template.flags = c::TaskFlags {
        ended_by: c::EndedBy::Standing,
        conversation: false,
        listed: true,
        retention: c::Retention::Kept,
    };
    template.tracked = None;
    template.label = 3;
    let creating = project.creating.as_mut().unwrap();
    creating.within.charters = List::from_boxed(Box::new([9, 13, 14]));
    me.charters = List::from_boxed(Box::new([c::MeCharter { number: 14, name: b"triager".as_slice().into() }]));
    me
}
#[test]
fn role_start_fills_the_named_template() {
    for (extra, charter) in [
        (&[][..], 13),
        (&["--charter", "9"][..], 9),
        (&["--charter", "14"][..], 14),
        (&["--charter", "triager"][..], 14),
    ] {
        let argv = f::extended(START, extra);
        let mut root = f::choice_root(me());
        let call = root.submit(argv.as_slice());
        let c::Ask::Create { project, tasks } = f::act_ask(&root, call) else { panic!("create") };
        assert_eq!(*project, 2);
        assert_eq!(tasks.len(), 1);
        let task = tasks.get(0).unwrap();
        assert_eq!(task.executor, c::Executor::Agent { charter });
        assert_eq!(task.spec.words.bytes(), b"Owns the tests");
        assert_eq!(task.contract, c::NewContract::Report { words: crate::limits::TEXT });
        assert_eq!(task.authority.spend, 50);
        assert_eq!(task.budget, c::NewBudget::Named);
        assert_eq!(task.authority.deadline, None);
        assert_eq!(task.deadline, c::NewDeadline::Named);
        assert_eq!(task.cadence, Some(STOCK_CADENCE));
        assert_eq!(task.tracked, None);
        assert_eq!(task.label, 3);
        assert_eq!(task.flags.ended_by, c::EndedBy::Standing);
        assert!(!task.flags.conversation && task.flags.listed);
        assert_eq!(task.flags.retention, c::Retention::Kept);
        assert!(task.llm.is_none());
        assert_eq!(root.sent_name(call), Some(f::named("k")));
        root.done(call, c::Outcome::Document(c::DocumentOutcome::Created { first: 41, last: 41, given: None }));
        assert_eq!(root.answer(call).unwrap().stdout.as_ref(), b"done: task 41, role\n");
    }
}
fn start_with<'a>(budget: &'a str, text: &'a str, flags: &[&'a str]) -> List<&'a str> {
    f::extended(&["role", "start", "--project", "2", "--budget", budget, text, "--key", "k"], flags)
}

#[test]
fn role_start_writes_the_same_grant_in_a_create_and_a_proposal() {
    let argv = start_with(
        "5",
        "Owns the tests\nEach week\n\n",
        &["--may-tighten", "ci", "--way", "fast", "--may-set", "llm", "--way", "milestone"],
    );
    for propose in [false, true] {
        let mut offered = me();
        if propose {
            let creating = offered.projects.get_mut(0).unwrap().creating.as_mut().unwrap();
            creating.within.budget = 499;
            creating.beyond = c::Beyond::Proposed { to: c::Recipient::Role { project: 2, role: 9 } };
        } else {
            offered.projects.get_mut(0).unwrap().creating.as_mut().unwrap().within.budget = 500;
        }
        let mut root = f::choice_root(offered);
        let call = root.submit(argv.as_slice());
        let ask = f::act_ask(&root, call);
        let tasks = if propose {
            let c::Ask::Propose { project: 2, action: c::ProposeAction::Batch { tasks }, .. } = ask else {
                panic!("expected the role's proposal: {ask:?}");
            };
            tasks
        } else {
            let c::Ask::Create { project: 2, tasks } = ask else { panic!("expected the role's create: {ask:?}") };
            tasks
        };
        assert_eq!(tasks.len(), 1);
        assert_eq!(
            tasks.get(0).unwrap().spec.words.bytes(),
            b"Owns the tests\nEach week\n\nWays: fast, milestone\nMay set: llm\nMay tighten: ci\n",
        );
        let (outcome, expected) = if propose {
            (
                c::DocumentOutcome::Proposed { proposal: 17, to: 9 },
                b"proposed: p73/17, to role 9 in project 2\n".as_slice(),
            )
        } else {
            (c::DocumentOutcome::Created { first: 41, last: 41, given: None }, b"done: task 41, role\n".as_slice())
        };
        root.done(call, c::Outcome::Document(outcome));
        assert_eq!(root.answer(call).unwrap().stdout.as_ref(), expected);
    }
}

#[test]
fn role_start_warns_on_obsolete_grants_and_omits_the_flag() {
    for (text, flags, expected_words, expected_warning) in [
        (
            "Owns the tests",
            &["--way", "fast", "--may-set", "questions"][..],
            "Owns the tests\n\nWays: fast\n",
            "warning: line 4: `questions`: questions always go up; read and ignored\n",
        ),
        (
            "Owns the tests\nWays: fast\nMay set: questions",
            &[],
            "Owns the tests\nWays: fast\nMay set: questions",
            "warning: line 3: `questions`: questions always go up; read and ignored\n",
        ),
    ] {
        let argv = start_with("0.50", text, flags);
        let mut root = f::choice_root(me());
        let call = root.submit(argv.as_slice());
        let c::Ask::Create { tasks, .. } = f::act_ask(&root, call) else { panic!("role creation") };
        assert_eq!(tasks.get(0).expect("one role").spec.words.bytes(), expected_words.as_bytes());
        root.done(call, c::Outcome::Document(c::DocumentOutcome::Created { first: 41, last: 41, given: None }));
        let answer = root.answer(call).expect("role start replied");
        assert_eq!(answer.status, 0);
        assert_eq!(answer.stdout.as_ref(), b"done: task 41, role\n");
        assert_eq!(answer.stderr.as_ref(), expected_warning.as_bytes());
    }
}

// The day override is distinct from template 7 on both batch paths.
const CADENCE_OVERRIDE: &str = "2026-12-07T09:30Z/1d";
const OVERRIDE_ANCHOR: Wall = Wall::from_nanos(1_796_635_800_000_000_000); // 2026-12-07 09:30 UTC
const DAY: Duration = Duration::from_secs(86_400);

#[test]
fn role_start_sends_a_cadence_override_in_a_create() {
    for (flag, period) in [
        (CADENCE_OVERRIDE, DAY),
        ("2026-12-07T09:30Z/60m", Duration::from_secs(3_600)), // Lower bound
        ("2026-12-07T09:30Z/8784h", Duration::from_secs(31_622_400)), // Upper bound
    ] {
        let argv = start_with("0.50", "Owns the tests", &["--cadence", flag]);
        let mut root = f::choice_root(me());
        let call = root.submit(argv.as_slice());
        let c::Ask::Create { tasks, .. } = f::act_ask(&root, call) else { panic!("create") };
        assert_eq!(tasks.get(0).expect("standing task").cadence, Some(c::Cadence { anchor: OVERRIDE_ANCHOR, period }));
    }
}

#[test]
fn role_start_sends_a_cadence_override_in_a_proposal() {
    let mut offered = me();
    let creating = offered.projects.get_mut(0).unwrap().creating.as_mut().unwrap();
    creating.beyond = c::Beyond::Proposed { to: c::Recipient::Role { project: 2, role: 9 } };
    let argv = start_with("5", "Owns the tests", &["--cadence", CADENCE_OVERRIDE]);
    let mut root = f::choice_root(offered);
    let call = root.submit(argv.as_slice());
    let c::Ask::Propose { action: c::ProposeAction::Batch { tasks }, .. } = f::act_ask(&root, call) else {
        panic!("proposal")
    };
    assert_eq!(tasks.get(0).expect("standing task").cadence, Some(c::Cadence { anchor: OVERRIDE_ANCHOR, period: DAY }));
}

#[test]
fn role_start_refuses_a_bad_cadence_before_sending() {
    const CADENCE: u8 = 8;
    for flag in [
        "2026-12-32T09:30Z/1d",
        "2026-12-07T09:30Z/3600",
        "2026-12-07T09:30Z/3600s",
        "2026-12-07T09:30Z/59m",
        "2026-12-07T09:30Z/527041m",
    ] {
        let argv = start_with("0.50", "Owns the tests", &["--cadence", flag]);
        assert_eq!(
            f::parse(argv.as_slice()),
            Err(crate::jig::argv::Usage::Kind { tool: crate::jig::rows::ROLE_START_AT, form: 0, argument: CADENCE }),
            "{flag}",
        );
    }
}

#[test]
fn role_start_keeps_unflagged_words_verbatim() {
    for text in [
        "Owns the tests\n\n",
        "Owns the tests\nWays: fast",
        "May set: llm\nOwns the tests\nWays: fast  \n\n",
        "Hears: pull acme/vsr 41\nOwns the tests\n\n",
    ] {
        let argv = start_with("0.50", text, &[]);
        let mut root = f::choice_root(me());
        let call = root.submit(argv.as_slice());
        let c::Ask::Create { tasks, .. } = f::act_ask(&root, call) else { panic!("create") };
        assert_eq!(tasks.get(0).unwrap().spec.words.bytes(), text.as_bytes());
    }
}

#[test]
fn role_start_refuses_inline_grants_beside_any_grant_flag() {
    for flag in [["--way", "fast"], ["--may-set", "llm"], ["--may-tighten", "ci"]] {
        let argv = start_with("0.50", "Owns the tests\nWays: fast", &flag);
        let mut root = f::choice_root(me());
        let call = root.submit(argv.as_slice());
        let answer = root.answer(call).expect("local grant conflict");
        assert_eq!(answer.status, 1);
        assert_eq!(answer.stderr.as_ref(), b"give the grant once: use flags or grant lines in TEXT, not both\n");
        assert!(answer.stdout.is_empty());
        assert!(root.nothing_sent());
    }
}

#[test]
fn role_start_reports_the_first_grant_fault_before_sending() {
    for (text, flags, reason) in [
        (
            "Owns the tests",
            &["--way", "fast", "--may-set", "model"][..],
            "line 4: `May set:` names unknown value `model`\n",
        ),
        (
            "Owns the tests\nEach week\n\n",
            &["--way", "fast", "--may-tighten", "llm"],
            "line 5: `May tighten:` names `llm`, which only `May set:` gives\n",
        ),
        ("Owns the tests", &["--may-set", "llm"], "line 3: `May set:` needs a `Ways:` line\n"),
        (
            "Owns the tests\nWays: fast\nMay set: bogus\nMay tighten: llm",
            &[],
            "line 3: `May set:` names unknown value `bogus`\n",
        ),
    ] {
        let argv = start_with("0.50", text, flags);
        let mut root = f::choice_root(me());
        let call = root.submit(argv.as_slice());
        let answer = root.answer(call).expect("local grant fault");
        assert_eq!((answer.status, answer.stderr.as_ref()), (1, reason.as_bytes()));
        assert!(answer.stdout.is_empty());
        assert!(root.nothing_sent());
    }
}

#[test]
fn role_start_writes_hears_in_flag_order_after_the_grant_or_a_blank_line() {
    for grant in [false, true] {
        let flags: &[&str] = if grant {
            &[
                "--hears",
                "landings acme/vsr main src/ include/",
                "--way",
                "fast",
                "--may-tighten",
                "ci",
                "--hears",
                "pull acme/vsr 19",
            ]
        } else {
            &["--hears", "landings acme/vsr main src/ include/", "--hears", "pull acme/vsr 19"]
        };
        let argv = start_with("5", "Owns the tests\n\n", flags);
        for propose in [false, true] {
            let mut offered = me();
            let creating = offered.projects.get_mut(0).unwrap().creating.as_mut().unwrap();
            creating.within.budget = if propose { 499 } else { 500 };
            if propose {
                creating.beyond = c::Beyond::Proposed { to: c::Recipient::Role { project: 2, role: 9 } };
            }
            let mut root = f::choice_root(offered);
            let call = root.submit(argv.as_slice());
            let ask = f::act_ask(&root, call);
            let tasks = match (propose, ask) {
                (false, c::Ask::Create { project: 2, tasks })
                | (true, c::Ask::Propose { project: 2, action: c::ProposeAction::Batch { tasks }, .. }) => tasks,
                (_, other) => panic!("expected a role batch: {other:?}"),
            };
            let prefix: &[u8] =
                if grant { b"Owns the tests\n\nWays: fast\nMay tighten: ci\n" } else { b"Owns the tests\n\n" };
            let expected = skein_lib::bytes::concat(&[
                prefix,
                b"Hears: landings acme/vsr main src/ include/\nHears: pull acme/vsr 19\n",
            ]);
            assert_eq!(tasks.get(0).unwrap().spec.words.bytes(), expected.as_ref());
        }
    }
}

#[test]
fn role_start_refuses_bad_excess_and_conflicting_hears_before_sending() {
    let five = [["--hears", "pull acme/vsr 21"]; 5];
    let argv = start_with("0.50", "Owns the tests", five.as_flattened());
    assert_eq!(
        f::parse(argv.as_slice()),
        Err(crate::jig::argv::Usage::Many { tool: crate::jig::rows::ROLE_START_AT, form: 0, argument: 7 }),
    );
    let inline_five = "Hears: pull acme/vsr 21\n".repeat(5);
    for (text, flags, why) in [
        (inline_five.as_str(), &[][..], "line 5: at most four"),
        ("Owns the tests", &["--hears", "landings acme/vsr"][..], "line 3: `Hears:`"),
        ("Owns the tests", &["--hears", "pull acme/vsr 7\nHears: pull acme/vsr 8"][..], "line 3: `Hears:`"),
        ("Owns the tests\nHears: pull acme/vsr 31", &["--hears", "pull acme/vsr 21"][..], "give topics once"),
        ("Owns the tests\nHears: timer acme/vsr 7", &[][..], "line 2: `Hears:`"),
    ] {
        let argv = start_with("0.50", text, flags);
        let mut root = f::choice_root(me());
        let call = root.submit(argv.as_slice());
        let answer = root.answer(call).expect("local Hears fault");
        assert_eq!(answer.status, 1);
        assert!(answer.stdout.is_empty());
        assert!(skein_lib::bytes::find(&answer.stderr, why.as_bytes()).is_some(), "{why}: {:?}", answer.stderr);
        assert!(root.nothing_sent());
    }
}

fn notes(bodies: &[(u64, &[u8])]) -> c::ReadResult {
    described_notes(b"now", bodies)
}
fn described_notes(description: &[u8], bodies: &[(u64, &[u8])]) -> c::ReadResult {
    let mut rows = List::with_capacity(u32::try_from(bodies.len()).unwrap());
    for (number, body) in bodies {
        rows.push(c::Note {
            number: *number,
            revision: c::Revision { value: 4 },
            scope: c::NoteScope::Task { project: f::PROJECT, task: f::TASK },
            description: f::document_text(description),
            body: c::DocumentText::complete(c::Text::new((*body).into(), crate::limits::LONG_TEXT).unwrap()),
            writer: c::NoteAuthor::Task { task: f::TASK, attempt: 1 },
            tasks: List::with_capacity(0),
            changed: Some(Wall::EPOCH),
            acts: List::with_capacity(0),
            cut: false,
        })
        .unwrap();
    }
    c::ReadResult::Value(c::ReadValue::Notes(Box::new(c::NotePage { rows, cut: false, before: None, after: None })))
}
fn assert_now(root: &f::Harness, call: u32, task: u64) {
    assert_note(root, call, task, b"now");
}
fn assert_note(root: &f::Harness, call: u32, task: u64, description: &[u8]) {
    assert_eq!(
        root.reads.get(&call).unwrap().1,
        c::Read::Notes {
            scope: c::NoteScope::Task { project: f::PROJECT, task },
            description: Some(c::Text::new(description.into(), 6).unwrap()),
            after: None,
        }
    );
}
#[test]
fn role_list_reads_label_three_and_each_now_headline() {
    for json in [false, true] {
        let mut root = f::signed_in(f::PARTY);
        let argv = f::extended(
            &["role", "list", "--project", "shop", "--after", "1122"],
            if json { &["--json"] } else { &[] },
        );
        let call = root.submit(argv.as_slice());
        assert_eq!(
            root.reads.get(&call).unwrap().1,
            c::Read::Tasks {
                query: c::TaskQuery {
                    parts: List::with_capacity(0),
                    project: Some(f::PROJECT),
                    requester: None,
                    root: None,
                    parent: None,
                    label: Some(3),
                    phase: None,
                    executor: None,
                    tracked: None,
                    work_roots: false,
                    order: c::QueryOrder::Number
                },
                live: Some(f::cursor()),
                ended: None,
            }
        );
        let mut row = f::task_line();
        row.chip.executor = c::ChipExecutor::Agent { charter: 13, scope: None };
        row.chip.phase = c::Phase::Idle;
        row.budget.left = 47;
        let mut second = row.clone();
        second.chip.task = 42;
        let tasks = c::TaskPage {
            ended_mark: 0,
            live: List::from_boxed(Box::new([row, second])),
            live_after: Some(f::cursor()),
            ended: c::EndedGroup::None,
        };
        root.serve(call, c::ReadResult::Value(c::ReadValue::Tasks(Box::new(tasks))));
        assert_now(&root, call, 41);
        root.serve(call, notes(&[(9, b"Not this later note"), (2, b"Waiting for CI\nThen check the tests")]));
        assert_now(&root, call, 42);
        root.serve(call, notes(&[]));
        let printed = root.answer(call).unwrap();
        assert_eq!(printed.status, 0);
        if json {
            f::unique_keys(&printed.stdout).unwrap();
            assert_eq!(printed.stdout.as_ref(), br#"{"roles":[{"task":41,"charter":13,"state":"idle","left":47,"now":"Waiting for CI"},{"task":42,"charter":13,"state":"idle","left":47,"now":null}],"after":"1122"}"#);
        } else {
            assert_eq!(printed.stdout.as_ref(), b"41 \xc2\xb7 charter 13 \xc2\xb7 idle \xc2\xb7 left 0.47 \xc2\xb7 Waiting for CI\n42 \xc2\xb7 charter 13 \xc2\xb7 idle \xc2\xb7 left 0.47 \xc2\xb7 no status yet\nread on with: role list --project shop --after 1122\n");
        }
    }
}
#[test]
fn role_show_prints_the_task_and_its_whole_now_or_none() {
    let whole_body = "Where things stand\nNext: check the tests.\n".repeat(2500);
    for json in [false, true] {
        for (written, cut) in [(false, false), (true, false), (true, true)] {
            let mut root = f::signed_in(f::PARTY);
            let argv = f::extended(&["role", "show", "41"], if json { &["--json"] } else { &[] });
            let call = root.submit(argv.as_slice());
            assert_eq!(root.reads.get(&call).unwrap().1, c::Read::Task { task: 41 });
            root.serve(call, f::task_result(f::goal(f::TASK, f::waiting_on_me())));
            assert_now(&root, call, 41);
            let body = if cut { b"Where things stand\n" } else { whole_body.as_bytes() };
            let rows = [(2, body)];
            let mut answer = notes(if written { &rows } else { &[] });
            if cut {
                let c::ReadResult::Value(c::ReadValue::Notes(page)) = &mut answer else { panic!("notes page") };
                page.rows.get_mut(0).expect("first note").body.cut = true;
            }
            root.serve(call, answer);
            let printed = root.answer(call).unwrap();
            assert_eq!(printed.status, 0, "{printed:?}");
            if json {
                f::unique_keys(&printed.stdout).unwrap();
                assert!(printed.stdout.starts_with(br#"{"task":"#));
                if written {
                    assert!(f::has(&printed, br#""now":{"number":2,"revision":4,"written":0,"body":"#));
                    let document = crate::jig::json::document_depth(&printed.stdout, 128).unwrap();
                    let mut whole = false;
                    for at in 0..document.len() {
                        whole |= document.text(document.token(at).unwrap()) == Some(body);
                    }
                    assert!(whole);
                    assert!(printed.stdout.ends_with(if cut { br#","cut":true}}"# } else { br#","cut":false}}"# }));
                } else {
                    assert!(printed.stdout.ends_with(br#","now":null}"#));
                }
            } else {
                assert!(printed.stdout.starts_with(b"task 41"));
                if written {
                    assert!(f::has(&printed, b"Status: note 2 revision 4 updated 1970-01-01 00:00 UTC\n"));
                    let unmarked = if cut {
                        printed.stdout.strip_suffix(b"status body cut; report it\n").expect("cut status marker")
                    } else {
                        &printed.stdout
                    };
                    assert!(unmarked.ends_with(body));
                } else {
                    assert!(printed.stdout.ends_with(b"no status yet\n"));
                }
            }
        }
    }
}

#[test]
fn role_show_distinguishes_unread_status_from_absent_status() {
    let (mut root, call) = f::read_call(&["role", "show", "41"]);
    root.serve(call, f::task_result(f::goal(f::TASK, c::WaitsOn::Nothing)));
    assert_now(&root, call, 41);
    root.serve(call, c::ReadResult::None(c::ReadNone::Unknown));
    let printed = root.answer(call).expect("unread status");
    assert_eq!(printed.status, 1);
    assert!(printed.stdout.is_empty());
    assert_eq!(printed.stderr.as_ref(), b"status could not be read\n");
}
