use crate::tests::fixtures;
use jig_client::contract::{Admission, ReadNone, ReadResult};
#[test]
fn a_task_read_prints_its_document() {
    let (mut root, call, task) = fixtures::task_read();
    root.serve(call, fixtures::task_result(task));
    let answer = root.answer(call).expect("answered once the read is");
    assert_eq!(answer.status, 0);
    fixtures::check_golden("task_goal_waiting", &answer.stdout);
}
fn task_with_unread_words() -> jig_client::contract::Task {
    use jig_client::contract as c;
    let mut task = fixtures::goal(
        41,
        c::WaitsOn::Party { whom: c::Whom::Person(42), entries: 1, task: 42, kind: c::WaitedFor::Question },
    );
    task.requester = c::Requester::Person(42);
    task.unread = skein_lib::List::with_capacity(2);
    for (message, at, seen, head, bytes) in [
        (77, 1_794_996_120_000_000_000, true, b"Also add a /ready endpoint\nbeside /health.".as_slice(), 42),
        (80, 1_795_002_000_000_000_000, false, b"And keep the old route for".as_slice(), 300),
    ] {
        task.unread
            .push(c::UnreadWords {
                message,
                by: c::Requester::Person(42),
                at: skein_lib::Wall::from_nanos(at),
                seen,
                head: c::Text::new(Box::from(head), 256).unwrap(),
                bytes,
            })
            .unwrap();
    }
    task
}

#[test]
fn a_task_read_prints_unread_words_after_its_wait() {
    let mut root = fixtures::signed_in(42);
    let call = root.submit(fixtures::TASK_CALL);
    root.serve(call, fixtures::task_result(task_with_unread_words()));
    let answer = root.answer(call).expect("task answered");
    assert_eq!(answer.status, 0);
    fixtures::check_golden("task_goal_unread", &answer.stdout);
    // The existing empty document's golden has no unread header.
    let empty = fixtures::read_answer(fixtures::TASK_CALL, fixtures::task_result(fixtures::task_read().2));
    fixtures::check_golden("task_goal_waiting", &empty.stdout);
}

#[test]
fn a_task_json_read_keeps_unread_words_and_an_empty_array() {
    let mut root = fixtures::signed_in(42);
    let call = root.submit(fixtures::TASK_JSON_CALL);
    root.serve(call, fixtures::task_result(task_with_unread_words()));
    let answer = root.answer(call).expect("task answered");
    assert_eq!(answer.status, 0);
    fixtures::unique_keys(&answer.stdout).expect("valid task JSON");
    let expected = br#""unread":[{"message":77,"by":{"person":42},"at":1794996120000000000,"seen":true,"head":"Also add a /ready endpoint\nbeside /health.","bytes":42},{"message":80,"by":{"person":42},"at":1795002000000000000,"seen":false,"head":"And keep the old route for","bytes":300}]"#;
    assert!(skein_lib::bytes::find(&answer.stdout, expected).is_some());
    let empty = fixtures::read_answer(fixtures::TASK_JSON_CALL, fixtures::task_result(fixtures::task_read().2));
    assert!(skein_lib::bytes::find(&empty.stdout, br#""unread":[]"#).is_some());
    for document in [answer, empty] {
        assert!(fixtures::has(&document, br#""received":[],"received_count":0"#), "{document:?}");
    }
}

#[test]
fn a_tool_heavy_chat_keeps_its_conversation_words() {
    for json in [false, true] {
        for payloads in [false, true] {
            let argv = fixtures::extended(fixtures::CHAT_CALL, if json { &["--json"] } else { &[] });
            let (mut root, call) = fixtures::read_call(argv.as_slice());
            root.serve(call, fixtures::settings_conversation(payloads));
            root.end(call, &fixtures::run_watch(), jig_client::contract::WatchEnd::SubjectEnded);
            root.omit_chat_request(call);
            let answer = root.answer(call).expect("conversation answered");
            assert_eq!(answer.status, 0);
            assert!(answer.stderr.is_empty());
            assert!(answer.stdout.len() < usize::try_from(crate::limits::TEXT).expect("text bound fits"));
            let mut previous = None;
            for words in fixtures::CONVERSATION_WORDS {
                let at = skein_lib::bytes::find(&answer.stdout, words)
                    .expect("complete conversation words survive tool payloads");
                if let Some(previous) = previous {
                    assert!(previous < at, "conversation words remain chronological");
                }
                previous = Some(at);
            }
            assert!(skein_lib::bytes::find(&answer.stdout, b"bytes left").is_none());
            assert!(skein_lib::bytes::find(&answer.stdout, b"24 \xc2\xb7 \n").is_none());
            if json {
                fixtures::unique_keys(&answer.stdout).expect("valid conversation JSON");
            } else {
                conversation_boundaries(&answer.stdout);
            }
        }
        conversation_continuation(json);
    }
}
fn conversation_boundaries(stdout: &[u8]) {
    let mut previous = 0;
    for boundary in [
        b"run 1 began".as_slice(),
        b"turn 1.1",
        b"run 1 ended",
        b"24 \xc2\xb7 ",
        b"run 2 began",
        b"turn 2.9",
        b"run 2 ended",
        b"run 3 began",
        b"turn 3.1",
        b"run 3 ended",
        b"no more",
    ] {
        let at = skein_lib::bytes::find(stdout, boundary).expect("run boundary retained");
        assert!(previous <= at, "run boundaries remain chronological");
        previous = at;
    }
}
fn conversation_continuation(json: bool) {
    use jig_client::contract as c;
    let ReadResult::Value(c::ReadValue::Activity(mut page)) = fixtures::settings_conversation(true) else {
        unreachable!("conversation fixture")
    };
    let archive = page.rows.get_mut(1).expect("first turn").decoded.as_mut().expect("decoded archive");
    let c::TurnRead::Decoded(turn) = &mut archive.turn else { unreachable!("decoded fixture") };
    *turn.messages.get_mut(0).expect("assistant reply").blocks.get_mut(2).expect("words after payloads") =
        c::Block::Text(fixtures::text(fixtures::LONG_PART));
    let archive = archive.clone();
    let argv = fixtures::extended(fixtures::CHAT_CALL, if json { &["--json"] } else { &[] });
    let (mut root, call) = fixtures::read_call(argv.as_slice());
    root.serve(call, ReadResult::Value(c::ReadValue::Activity(page)));
    root.end(call, &fixtures::run_watch(), c::WatchEnd::SubjectEnded);
    root.omit_chat_request(call);
    let answer = root.answer(call).expect("paged conversation");
    assert_eq!(answer.status, 0);
    assert!(skein_lib::bytes::find(&answer.stdout, b"task turn 41 1.1 --part 4 --from 65536").is_some());
    assert!(answer.stdout.len() < usize::try_from(crate::limits::TEXT).expect("text bound fits"));
    let argv = fixtures::extended(
        &["task", "turn", "41", "1.1", "--part", "4", "--from", "65536"],
        if json { &["--json"] } else { &[] },
    );
    let answer = fixtures::read_answer(argv.as_slice(), ReadResult::Value(c::ReadValue::Turn(Box::new(archive))));
    assert_eq!(answer.status, 0);
    assert!(
        skein_lib::bytes::find(&answer.stdout, if json { br#""text":"x","bytes_left":0"# } else { b"\nx\n" }).is_some()
    );
}
#[test]
fn a_closed_chat_reads_its_kept_conversation() {
    use jig_client::contract as c;
    for json in [false, true] {
        for end_first in [false, true] {
            let argv = fixtures::extended(fixtures::CHAT_CALL, if json { &["--json"] } else { &[] });
            let (mut root, call) = fixtures::read_call(argv.as_slice());
            if end_first {
                root.end(call, &fixtures::run_watch(), c::WatchEnd::SubjectEnded);
                assert!(root.answer(call).is_none(), "activity still pending");
            }
            root.serve(call, fixtures::kept_conversation());
            if !end_first {
                assert!(root.answer(call).is_none(), "run slot still pending");
                root.end(call, &fixtures::run_watch(), c::WatchEnd::SubjectEnded);
            }
            root.omit_chat_request(call);
            let answer = root.answer(call).expect("kept conversation answered");
            assert_eq!(answer.status, 0);
            assert!(answer.stderr.is_empty());
            let mut previous = None;
            for words in fixtures::KEPT_TURNS {
                let at = skein_lib::bytes::find(&answer.stdout, words).expect("kept turn printed");
                if let Some(previous) = previous {
                    assert!(previous < at, "kept turns remain in order");
                }
                previous = Some(at);
            }
            if json {
                skein_json::tokenizer::validate(
                    &answer.stdout,
                    &skein_json::tokenizer::Limits {
                        depth: 16,
                        string: 0,
                        number: 20,
                        chunk: 256,
                        length: u32::try_from(answer.stdout.len()).expect("small conversation"),
                    },
                )
                .expect("one valid JSON document");
                assert!(skein_lib::bytes::find(&answer.stdout, br#""run":"#).is_none());
            }
        }
    }
}
#[test]
fn an_inbox_answer_is_acknowledged_in_the_chat_conversation() {
    let (mut root, call) = fixtures::read_call(fixtures::CHAT_CALL);
    root.serve(call, fixtures::answered_question());
    root.end(call, &fixtures::run_watch(), jig_client::contract::WatchEnd::SubjectEnded);
    root.omit_chat_request(call);
    let answer = root.answer(call).expect("conversation answered");
    assert_eq!(answer.status, 0);
    assert!(skein_lib::bytes::find(&answer.stdout, b"10 \xc2\xb7 You answered question 2 in your inbox\n").is_some());
}
#[test]
fn a_task_run_read_of_an_ended_task_prints_the_task() {
    use jig_client::contract as c;
    for json in [false, true] {
        let plain = fixtures::extended(fixtures::TASK_CALL, if json { &["--json"] } else { &[] });
        let argv = fixtures::extended(plain.as_slice(), &["--run"]);
        let task = fixtures::ended_task(c::Phase::Done);
        let expected = fixtures::read_answer(plain.as_slice(), fixtures::task_result(task.clone()));
        for end_first in [false, true] {
            let (mut root, call) = fixtures::read_call(argv.as_slice());
            if end_first {
                root.end(call, &fixtures::run_watch(), c::WatchEnd::SubjectEnded);
            }
            root.serve(call, fixtures::task_result(task.clone()));
            if !end_first {
                assert!(root.answer(call).is_none(), "run slot still pending");
                root.end(call, &fixtures::run_watch(), c::WatchEnd::SubjectEnded);
            }
            let answer = root.answer(call).expect("ended task answered");
            assert_eq!(answer.status, 0);
            assert!(answer.stderr.is_empty());
            assert_eq!(answer.stdout, expected.stdout);
        }
    }
}
#[test]
fn a_chat_read_whose_watch_is_refused_still_fails() {
    use jig_client::contract as c;
    for (json, expected) in [(false, b"watch ended\n".as_slice()), (true, b"{\"error\":\"watch ended\"}")] {
        let argv = fixtures::extended(fixtures::CHAT_CALL, if json { &["--json"] } else { &[] });
        let (mut root, call) = fixtures::read_call(argv.as_slice());
        root.serve(call, fixtures::kept_conversation());
        root.end(call, &fixtures::run_watch(), c::WatchEnd::NotAllowed);
        let answer = root.answer(call).expect("refusal answered");
        assert_eq!(answer.status, 2);
        assert!(answer.stdout.is_empty());
        assert_eq!(answer.stderr.as_ref(), expected);
    }
}
#[test]
fn a_proposable_act_says_to_whom() {
    let (mut root, call, mut task) = fixtures::task_read();
    task.acts.get_mut(0).expect("first offer").admission =
        Admission::Proposed { to: jig_client::contract::Recipient::Party(fixtures::PARTY) };
    root.serve(call, fixtures::task_result(task));
    fixtures::check_golden("task_proposed", &root.answer(call).expect("read answered").stdout);
}
#[test]
fn a_refused_act_says_why_without_a_call() {
    let (mut root, call, mut task) = fixtures::task_read();
    task.acts.get_mut(0).expect("first offer").admission =
        Admission::Refused(jig_client::contract::Refusal::NotOffered);
    root.serve(call, fixtures::task_result(task));
    fixtures::check_golden("task_refused", &root.answer(call).expect("read answered").stdout);
}
#[test]
fn me_prints_the_live_frame() {
    use jig_client::contract as c;
    use skein_lib::List;
    let mut me = fixtures::chat_me(fixtures::CHAT_BUDGET);
    me.budgets = c::Budgets::Off;
    let project = me.projects.get_mut(0).expect("project");
    project.creating = None;
    let ask = project.templates.get(0).expect("Ask temper").clone();
    let mut chat = project.templates.get(1).expect("chat").clone();
    chat.name = Some(b"chat".as_slice().into());
    chat.executor = c::TemplateExecutor::Charter(17);
    project.templates = List::from_boxed(Box::new([chat, ask]));
    me.charters = List::from_boxed(Box::new([
        c::MeCharter { number: 11, name: b"ask-temper".as_slice().into() },
        c::MeCharter { number: 17, name: b"chat".as_slice().into() },
    ]));
    for (argv, golden) in [(fixtures::ME_CALL, "me"), (fixtures::ME_JSON_CALL, "me_json")] {
        let mut root = fixtures::started(List::with_capacity(fixtures::EMPTY));
        root.deliver(jig_client::contract::Delivery::Me(Box::new(me.clone())));
        let call = root.submit(argv);
        let answer = root.answer(call).expect("live frame answered");
        if temper_test_env::rewrite() {
            std::fs::write(std::path::Path::new("src/tests/golden").join(golden).with_extension("txt"), &answer.stdout)
                .expect("write me golden");
        }
        assert_eq!((answer.status, answer.stdout), (0, fixtures::golden(golden)), "{golden}");
    }
}
/// `me` prints its retention in whole seconds, as ctl's help prints a duration (QA finding 13).
#[test]
fn me_prints_its_retention_in_whole_seconds() {
    for retention in [skein_lib::Duration::from_secs(86_400), skein_lib::Duration::from_nanos(86_400_999_999_999)] {
        let mut root = fixtures::started(skein_lib::List::with_capacity(fixtures::EMPTY));
        let mut me = fixtures::me(fixtures::PARTY);
        me.retention = retention;
        root.deliver(jig_client::contract::Delivery::Me(Box::new(me)));
        let call = root.submit(fixtures::ME_CALL);
        let answer = root.answer(call).expect("me answered from the live frame");
        assert_eq!(answer.status, 0);
        assert!(skein_lib::bytes::find(&answer.stdout, b"\nretention: 86400 seconds\n").is_some());
        assert!(skein_lib::bytes::find(&answer.stdout, b" ns").is_none());
    }
}
#[test]
fn me_explains_creating_delegation_bounds() {
    let mut root = fixtures::started(skein_lib::List::with_capacity(fixtures::EMPTY));
    let mut me = fixtures::chat_me(0);
    let creating = me.projects.get_mut(0).expect("one project").creating.as_mut().expect("creating bounds");
    creating.within.authority.authority.delegation.tasks = 31;
    creating.within.authority.authority.delegation.depth = 5;
    root.deliver(jig_client::contract::Delivery::Me(Box::new(me)));
    let call = root.submit(fixtures::ME_CALL);
    let answer = root.answer(call).expect("me answered from the live frame");
    assert_eq!(answer.status, 0);
    for words in [
        b"; tasks 31; depth 5 }".as_slice(),
        b"creating delegation: tasks = min(role tasks, deployment tree tasks) - 1; depth = role depth - 1",
        b"the root task consumes one task and one depth level",
    ] {
        assert!(skein_lib::bytes::find(&answer.stdout, words).is_some(), "{:?}", answer.stdout);
    }
}

#[test]
fn no_call_runs_before_me_is_live() {
    let mut root = fixtures::started(skein_lib::List::with_capacity(fixtures::EMPTY));
    let call = root.submit(fixtures::TASK_CALL);
    assert_eq!(root.reads.len(), 0);
    root.deliver(jig_client::contract::Delivery::Me(Box::new(fixtures::me(fixtures::PARTY))));
    assert_eq!(
        root.reads.get(&call).expect("read after live me").1,
        jig_client::contract::Read::Task { task: fixtures::TASK }
    );
}
#[test]
fn each_read_none_exits_as_the_table_says() {
    for (why, status, message) in [
        (ReadNone::Unknown, 2, b"unknown\n".as_slice()),
        (ReadNone::Refused, 2, b"refused\n"),
        (ReadNone::Gone, 2, b"gone\n"),
        (ReadNone::Busy, 1, b"busy\n"),
        (ReadNone::SignedOut, 1, b"signed out\n"),
        (ReadNone::Unreachable, 1, b"unreachable\n"),
        (ReadNone::Malformed, 1, b"malformed document\n"),
        (ReadNone::TooLarge { bytes: fixtures::TOO_LARGE }, 1, b"document limit\n"),
    ] {
        let (mut root, call) = fixtures::read_call(fixtures::TASK_CALL);
        root.serve(call, ReadResult::None(why));
        let answer = root.answer(call).expect("none is terminal");
        assert_eq!((answer.status, answer.stderr.as_ref()), (status, message), "{why:?}");
    }
}
#[test]
fn a_result_past_the_text_limit_says_how_much_is_left() {
    let (mut root, call, mut task) = fixtures::task_read();
    let mut words = skein_lib::Writer::new(usize::try_from(fixtures::LONG_WORDS).expect("fixture size"));
    for _ in 0..fixtures::LONG_WORDS {
        words.put(b"x").expect("fixture length");
    }
    task.spec.specification.words = fixtures::document_text(&words.finish());
    root.serve(call, fixtures::task_result(task));
    let answer = root.answer(call).expect("cut result answered");
    fixtures::check_golden("task_cut", &answer.stdout);
}

#[test]
fn a_bounded_offer_prints_its_whole_bounds() {
    for (beyond, golden) in [
        (
            jig_client::contract::Beyond::Proposed { to: jig_client::contract::Recipient::Party(fixtures::PARTY) },
            "task_bounded_proposed",
        ),
        (jig_client::contract::Beyond::Refused(jig_client::contract::Refusal::NotOffered), "task_bounded_refused"),
    ] {
        let (mut root, call, mut task) = fixtures::task_read();
        task.acts.get_mut(0).expect("first offer").admission = fixtures::bounded_offer(beyond);
        root.serve(call, fixtures::task_result(task));
        fixtures::check_golden(golden, &root.answer(call).expect("read answered").stdout);
    }
}

#[test]
fn an_owner_resource_path_is_printed_whole() {
    let (mut root, call, mut task) = fixtures::task_read();
    fixtures::long_resource(&mut task);
    root.serve(call, fixtures::task_result(task));
    fixtures::check_golden("task_whole_path", &root.answer(call).expect("read answered").stdout);
}

#[test]
fn an_act_with_no_tool_prints_its_name() {
    let mut printed_by_admission = skein_lib::List::with_capacity(fixtures::NO_TOOL_CASES);
    let mut expected = skein_lib::List::with_capacity(fixtures::NO_TOOL_CASES);
    for (admission, golden) in [
        (Admission::Allowed, "task_no_tool"),
        (Admission::Proposed { to: jig_client::contract::Recipient::Party(fixtures::PARTY) }, "task_no_tool_proposed"),
        (Admission::Refused(jig_client::contract::Refusal::NotOffered), "task_no_tool_refused"),
        (
            fixtures::bounded_offer(jig_client::contract::Beyond::Refused(jig_client::contract::Refusal::NotOffered)),
            "task_no_tool_bounded",
        ),
    ] {
        let (mut root, call, mut task) = fixtures::task_read();
        let offer = task.acts.get_mut(0).expect("first offer");
        offer.act = jig_client::contract::ActKind::Take;
        offer.admission = admission;
        root.serve(call, fixtures::task_result(task));
        let printed = root.answer(call).expect("read answered");
        fixtures::check_golden(golden, &printed.stdout);
        printed_by_admission.push((golden, printed.stdout)).expect("every row");
        expected.push((golden, fixtures::golden(golden))).expect("every row");
    }
    assert_eq!(printed_by_admission, expected);
}
#[test]
fn task_json_names_the_nested_contract_fields() {
    let (mut root, call) = fixtures::read_call(fixtures::TASK_JSON_CALL);
    root.serve(call, fixtures::task_result(fixtures::goal(fixtures::TASK, fixtures::waiting_on_me())));
    let answer = root.answer(call).expect("JSON read answered");
    let field = br#""waits_on":{"party":{"whom":{"person":73},"entries":1,"task":42,"kind":"question"}}"#;
    let mut found = false;
    for bytes in answer.stdout.windows(field.len()) {
        if bytes == field {
            found = true;
            break;
        }
    }
    assert!(found);
}

#[test]
fn an_ended_task_json_has_one_result_member() {
    use jig_client::contract as c;
    let report = c::ResultValue::Report(fixtures::document_text(b"Final task report"));
    let ending = c::ChipEnding::Done(report);
    let mut task = fixtures::ended_task(c::Phase::Done);
    task.result = Some(c::TaskResult::Ending(Box::new(ending.clone())));
    let ended = fixtures::ended_task_result(task.clone(), c::Ending::Task(Box::new(ending)));

    let direct = fixtures::read_answer(fixtures::TASK_JSON_CALL, ended.clone());
    let (mut root, call) = fixtures::waiting_call(fixtures::WAIT_TASK, fixtures::UNTIL_ENDED);
    root.end(call, &fixtures::task_watch(), c::WatchEnd::SubjectEnded);
    root.serve(call, ended);
    let waited = root.answer(call).expect("ended wait answered");
    assert_eq!(waited.stdout, fixtures::met_json(&direct.stdout));
    for answer in [direct, waited] {
        assert_eq!(answer.status, 0);
        fixtures::unique_keys(&answer.stdout).expect("every ended task object has unique keys");
        let fields = br#""ending":{"task":{"done":{"report":{"bytes":"Final task report","cut":false}}}},"value":{"report":{"bytes":"Final task report","cut":false}}"#;
        assert!(skein_lib::bytes::find(&answer.stdout, fields).is_some(), "whole record ending and value");
    }

    let live = fixtures::read_answer(fixtures::TASK_JSON_CALL, fixtures::task_result(task));
    let own = br#""result":{"ending":{"done":{"report":{"bytes":"Final task report","cut":false}}}}"#;
    assert!(skein_lib::bytes::find(&live.stdout, own).is_some(), "live task form retains its own result");
}

#[test]
fn an_ended_landed_change_json_names_its_task_and_pull() {
    use jig_client::contract as c;
    let landed = c::ResultValue::Change {
        kind: 1,
        part: c::Part { connector: 1, kind: c::PartKind::Resource, key: c::PartKey::Number(19) },
        words: fixtures::document_text(b"2222222222222222222222222222222222222222\npull request #19 of acme/app"),
    };
    let ending = c::ChipEnding::Done(landed.clone());
    let mut task = fixtures::ended_task(c::Phase::Ended);
    task.result = Some(c::TaskResult::Ending(Box::new(ending.clone())));
    let mut ended = fixtures::ended_task_result(task, c::Ending::Task(Box::new(ending)));
    let ReadResult::Value(c::ReadValue::Ended(receipt)) = &mut ended else { panic!("ended receipt") };
    let c::EndedValue::Task { result, .. } = &mut receipt.value else { panic!("ended task") };
    result.value = Some(landed);

    let answer = fixtures::read_answer(fixtures::TASK_JSON_CALL, ended);
    assert_eq!(answer.status, 0);
    fixtures::unique_keys(&answer.stdout).expect("a whole ended task object");
    let json = crate::jig::json::document_depth(&answer.stdout, 32).expect("task JSON");
    let chip = json.member(0, b"chip").expect("task chip");
    let result = json.member(0, b"result").expect("retained result");
    let value = json.member(result, b"value").expect("result value");
    let change = json.member(value, b"change").expect("change result");
    let part = json.member(change, b"part").expect("pull part");
    let key = json.member(part, b"key").expect("pull key");
    for (object, name, kind, bytes) in [
        (chip, b"task".as_slice(), skein_json::Kind::Number, b"41".as_slice()),
        (chip, b"phase", skein_json::Kind::String, b"ended"),
        (change, b"kind", skein_json::Kind::Number, b"1"),
        (key, b"number", skein_json::Kind::Number, b"19"),
    ] {
        let token = json.token(json.member(object, name).expect("expected field")).expect("field token");
        assert_eq!(token.kind, kind);
        assert_eq!(json.text(token), Some(bytes));
    }
}

#[test]
fn a_source_wait_keeps_its_unknown_deadline() {
    use jig_client::contract as c;
    for (state, expected) in [
        (c::TaskSourceState::Later { until: None }, b"later until unknown".as_slice()),
        (c::TaskSourceState::Limited { until: None }, b"limited until unknown".as_slice()),
    ] {
        let (mut root, call, mut task) = fixtures::task_read();
        task.run_wait =
            Some(c::TaskRunWait::Account { account: Some(43), source: Some(17), why: c::TaskWaitWhy::Source(state) });
        root.serve(call, fixtures::task_result(task));
        let answer = root.answer(call).expect("read answered");
        assert!(skein_lib::bytes::find(&answer.stdout, expected).is_some());
    }
}

#[test]
fn a_task_read_retains_its_named_payer() {
    let (mut root, call) = fixtures::read_call(fixtures::TASK_JSON_CALL);
    let mut task = fixtures::goal(fixtures::TASK, fixtures::waiting_on_me());
    task.kept_account = Some(43);

    root.serve(call, fixtures::task_result(task));
    let answer = root.answer(call).expect("read answered");
    assert!(skein_lib::bytes::find(&answer.stdout, br#""kept_account":43"#).is_some());
}

#[test]
fn a_task_read_retains_its_account_wait_reason() {
    use jig_client::contract as c;
    let (mut root, call) = fixtures::read_call(fixtures::TASK_JSON_CALL);
    let mut task = fixtures::goal(fixtures::TASK, fixtures::waiting_on_me());
    task.run_wait = Some(c::TaskRunWait::Account {
        account: Some(43),
        source: Some(17),
        why: c::TaskWaitWhy::Invalid(c::AccountWhy::Limited),
    });
    root.serve(call, fixtures::task_result(task));
    let answer = root.answer(call).expect("read answered");
    let field = br#""run_wait":{"account":{"account":43,"source":17,"why":{"invalid":"limited"}}}"#;
    assert!(skein_lib::bytes::find(&answer.stdout, field).is_some());
}

#[test]
fn an_untooled_wait_names_its_account_source_and_worker_in_text_and_json() {
    use jig_client::contract as c;
    for (argv, expected) in [
        (
            fixtures::TASK_JSON_CALL,
            br#""run_wait":{"account":{"account":4,"source":7,"why":{"untooled":{"worker":2}}}}"#.as_slice(),
        ),
        (fixtures::TASK_CALL, b"next run: account 4 source 7: untooled on worker 2".as_slice()),
    ] {
        let mut task = fixtures::goal(fixtures::TASK, fixtures::waiting_on_me());
        task.run_wait = Some(c::TaskRunWait::Account {
            account: Some(4),
            source: Some(7),
            why: c::TaskWaitWhy::Untooled { worker: 2 },
        });
        let answer = fixtures::read_answer(argv, fixtures::task_result(task));
        assert!(skein_lib::bytes::find(&answer.stdout, expected).is_some(), "{:?}", answer.stdout);
        if argv == fixtures::TASK_CALL {
            assert!(
                skein_lib::bytes::find(&answer.stdout, b"its program started without its tools on worker 2").is_some()
            );
            assert!(skein_lib::bytes::find(&answer.stdout, b"account verify 4 --source program").is_some());
        }
    }
}

#[test]
fn a_source_wait_prints_a_null_json_deadline() {
    use jig_client::contract as c;
    for state in [c::TaskSourceState::Later { until: None }, c::TaskSourceState::Limited { until: None }] {
        let (mut root, call) = fixtures::read_call(fixtures::TASK_JSON_CALL);
        let mut task = fixtures::goal(fixtures::TASK, fixtures::waiting_on_me());
        task.run_wait =
            Some(c::TaskRunWait::Account { account: Some(43), source: Some(17), why: c::TaskWaitWhy::Source(state) });
        root.serve(call, fixtures::task_result(task));
        let answer = root.answer(call).expect("read answered");
        assert!(skein_lib::bytes::find(&answer.stdout, br#""until":null"#).is_some());
    }
}

#[test]
fn dependency_waits_use_jigs_words_and_keep_their_counts() {
    for (argv, expected) in [
        (fixtures::TASK_CALL, b"waiting on: Kept by its dependencies".as_slice()),
        (fixtures::TASK_JSON_CALL, br#""dependencies":{"pending":[],"count":2}"#),
    ] {
        let task = fixtures::goal(
            fixtures::TASK,
            jig_client::contract::WaitsOn::Dependencies { pending: skein_lib::List::with_capacity(0), count: 2 },
        );
        let printed = fixtures::read_answer(argv, fixtures::task_result(task));
        assert!(skein_lib::bytes::find(&printed.stdout, expected).is_some());
    }
}
#[test]
fn a_circle_hold_keeps_its_json_category() {
    let mut latest = fixtures::chat_at(fixtures::TASK, jig_client::contract::RunStage::Idle, None);
    let task = fixtures::task_in(&mut latest);
    let jig_client::contract::ChipPhaseFacts { phase, .. } = task.chip.details.as_mut();
    *phase = jig_client::contract::ChipPhase::Held { reason: jig_client::contract::HoldCategory::Circle, revision: 1 };
    let printed = fixtures::read_answer(fixtures::TASK_JSON_CALL, fixtures::task_result(task.clone()));
    assert!(skein_lib::bytes::find(&printed.stdout, br#""reason":"circle""#).is_some());
}
#[test]
fn a_placed_hold_keeps_its_number_in_json() {
    use jig_client::contract as c;
    let mut latest = fixtures::chat_at(fixtures::TASK, c::RunStage::Idle, None);
    let task = fixtures::task_in(&mut latest);
    let c::ChipPhaseFacts { phase, .. } = task.chip.details.as_mut();
    *phase = c::ChipPhase::Held { reason: c::HoldCategory::Placed { hold: u64::MAX }, revision: 1 };
    let printed = fixtures::read_answer(fixtures::TASK_JSON_CALL, fixtures::task_result(task.clone()));
    assert!(skein_lib::bytes::find(&printed.stdout, br#""reason":{"placed":{"hold":18446744073709551615}}"#).is_some());
}
#[test]
fn a_refused_next_run_names_its_cause_in_text_and_json() {
    use jig_client::contract as c;
    // One minute after the epoch exercises the document's wall formatting.
    const AT: skein_lib::Wall = skein_lib::Wall::from_nanos(60_000_000_000);
    let rows = [
        (
            "reserved engine channel",
            c::TaskWaitRefused::Hello {
                kind: c::HostKind::Engine,
                at: AT,
                why: c::HelloRefusal::ReservedChannel,
                figures: None,
            },
            "next run: refused, engine refused at 00:01: channel zero belongs to the engine's own host",
            r#"{"refused":{"hello":{"kind":"engine","at":60000000000,"why":"reserved_channel","figures":null}}}"#,
        ),
        (
            "worker capacity",
            c::TaskWaitRefused::Hello {
                kind: c::HostKind::Worker,
                at: AT,
                why: c::HelloRefusal::Workers { limit: 4 },
                figures: None,
            },
            "next run: refused, worker refused at 00:01: no room for another worker, limit 4",
            r#"{"refused":{"hello":{"kind":"worker","at":60000000000,"why":{"workers":{"limit":4}},"figures":null}}}"#,
        ),
        (
            "worker position",
            c::TaskWaitRefused::Hello {
                kind: c::HostKind::Worker,
                at: AT,
                why: c::HelloRefusal::Position { worker: 3 },
                figures: None,
            },
            "next run: refused, worker refused at 00:01: unconfigured or occupied worker position 3",
            r#"{"refused":{"hello":{"kind":"worker","at":60000000000,"why":{"position":{"worker":3}},"figures":null}}}"#,
        ),
        (
            "worker agent window",
            c::TaskWaitRefused::Hello {
                kind: c::HostKind::Worker,
                at: AT,
                why: c::HelloRefusal::Agent { why: c::AgentShortfall::Window { charter: 2, model: 5 } },
                figures: None,
            },
            "next run: refused, worker refused at 00:01: agent window too small for charter 2, model position 5",
            r#"{"refused":{"hello":{"kind":"worker","at":60000000000,"why":{"agent":{"why":{"window":{"charter":2,"model":5}}}},"figures":null}}}"#,
        ),
        (
            "bounds turns",
            c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Turns { charter: 3 }),
                figures: Some(c::Figures { required: 100_000, offered: 800 }),
            },
            "next run: refused, no worker takes it: agent turns too few for charter 3",
            r#"{"refused":{"bounds":{"kind":"worker","why":{"turns":{"charter":3}},"figures":{"required":100000,"offered":800}}}}"#,
        ),
        (
            "bounds no common cause",
            c::TaskWaitRefused::Bounds { kind: c::HostKind::Worker, why: None, figures: None },
            "next run: refused, no worker takes it",
            r#"{"refused":{"bounds":{"kind":"worker","why":null,"figures":null}}}"#,
        ),
        (
            "hello figures",
            c::TaskWaitRefused::Hello {
                kind: c::HostKind::Worker,
                at: AT,
                why: c::HelloRefusal::Agent { why: c::AgentShortfall::Turns { charter: 3 } },
                figures: Some(c::Figures { required: 100_000, offered: 800 }),
            },
            "next run: refused, worker refused at 00:01: agent turns too few for charter 3",
            r#"{"refused":{"hello":{"kind":"worker","at":60000000000,"why":{"agent":{"why":{"turns":{"charter":3}}}},"figures":{"required":100000,"offered":800}}}}"#,
        ),
        (
            "time charter",
            c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Time { charter: 3 }),
                figures: None,
            },
            "next run: refused, no worker takes it: agent time too short for charter 3",
            r#"{"refused":{"bounds":{"kind":"worker","why":{"time":{"charter":3}},"figures":null}}}"#,
        ),
        (
            "waiting charter",
            c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Waiting { charter: 3 }),
                figures: None,
            },
            "next run: refused, no worker takes it: agent waiting too short for charter 3",
            r#"{"refused":{"bounds":{"kind":"worker","why":{"waiting":{"charter":3}},"figures":null}}}"#,
        ),
    ];
    for (name, cause, expected_text, expected_json) in rows {
        assert_next_run_refusal(name, cause, expected_text, expected_json);
    }
    assert_worker_reserve_refusals(AT);
}

#[test]
fn a_job_refusal_keeps_its_worker_kind_and_millisecond_figures_in_ctl() {
    use jig_client::contract as c;
    assert_next_run_refusal(
        "job deadline",
        c::TaskWaitRefused::Job {
            worker: Some(2),
            kind: 4,
            why: c::JobWhy::Short(c::JobShort::Deadline),
            figures: Some(c::Figures { required: 1_800_000, offered: 600_000 }),
        },
        "next run: refused, worker 2 takes job kind 4 for up to 600000 ms; this job's kind needs 1800000 ms",
        r#"{"refused":{"job":{"worker":2,"kind":4,"why":{"short":"deadline"},"figures":{"required":1800000,"offered":600000}}}}"#,
    );
    assert_next_run_refusal(
        "engine job untranslated",
        c::TaskWaitRefused::Job { worker: None, kind: 4, why: c::JobWhy::Untranslated, figures: None },
        "next run: refused, the engine's layouts cannot keep this job",
        r#"{"refused":{"job":{"worker":null,"kind":4,"why":"untranslated","figures":null}}}"#,
    );
}

fn assert_worker_reserve_refusals(at: skein_lib::Wall) {
    use jig_client::contract as c;
    let (name, cause, text, json) = (
        "worker stop bound",
        c::TaskWaitRefused::Hello {
            kind: c::HostKind::Worker,
            at,
            why: c::HelloRefusal::StopBound { grace: skein_lib::Duration::from_nanos(2000) },
            figures: None,
        },
        "next run: refused, worker refused at 00:01: would not stop before the engine's grace ends, allowed grace 2000 ns",
        r#"{"refused":{"hello":{"kind":"worker","at":60000000000,"why":{"stop_bound":{"grace":2000}},"figures":null}}}"#,
    );
    assert_next_run_refusal(name, cause, text, json);
    assert_next_run_refusal(
        "worker check reserve",
        c::TaskWaitRefused::Hello {
            kind: c::HostKind::Worker,
            at,
            why: c::HelloRefusal::Agent { why: c::AgentShortfall::Checks { charter: 2 } },
            figures: None,
        },
        "next run: refused, worker refused at 00:01: agent check timeout exceeds charter 2 reserve_time; see temper help settings for held revisions",
        r#"{"refused":{"hello":{"kind":"worker","at":60000000000,"why":{"agent":{"why":{"checks":{"charter":2,"member":"reserve_time"}}}},"figures":null}}}"#,
    );
}

fn assert_next_run_refusal(
    name: &str,
    cause: jig_client::contract::TaskWaitRefused,
    expected_text: &str,
    expected_json: &str,
) {
    use jig_client::contract as c;
    let mut task = fixtures::goal(fixtures::TASK, c::WaitsOn::Nothing);
    task.run_wait = Some(c::TaskRunWait::Refused(cause));
    let printed = fixtures::read_answer(fixtures::TASK_CALL, fixtures::task_result(task.clone()));
    let start = skein_lib::bytes::find(&printed.stdout, b"next run: ").expect("next-run line");
    let tail = printed.stdout.get(start..).expect("line within document");
    let end = skein_lib::bytes::find(tail, b"\n").expect("line ends");
    assert_eq!(tail.get(..end).expect("whole next-run line"), expected_text.as_bytes(), "{name}");
    let printed = fixtures::read_answer(fixtures::TASK_JSON_CALL, fixtures::task_result(task));
    let field = b"\"run_wait\":";
    let start = skein_lib::bytes::find(&printed.stdout, field).expect("run_wait field");
    let tail = printed.stdout.get(start.checked_add(field.len()).expect("field offset")..).expect("field value");
    let end = skein_lib::bytes::find(tail, b",\"spec_revision\":").expect("following task field");
    assert_eq!(tail.get(..end).expect("whole run_wait value"), expected_json.as_bytes(), "{name}");
}

#[test]
fn binary_paths_print_fixed_width_lowercase_hex() {
    use crate::jig::render::document;
    use skein_json::writer::{Encoder, Limits};
    // Each row is a scalar string, with no nested containers.
    const STRING_DEPTH: u32 = 0;
    for (bytes, expected) in [
        (b"".as_slice(), b"\"\"".as_slice()),
        (fixtures::DIGEST_BYTES.as_slice(), b"\"0123456789abcdef\""),
        (b"\x00\x0a\x80\xff", b"\"000a80ff\""),
    ] {
        let length = u32::try_from(expected.len()).expect("fixture JSON fits");
        let limits = Limits { depth: STRING_DEPTH, length };
        let mut measure = Encoder::measure(&limits);
        document::hex(bytes, &mut measure);
        assert_eq!(measure.measured(), Ok(length), "{bytes:?}");
        let mut write = Encoder::write(length, &limits);
        document::hex(bytes, &mut write);
        assert_eq!(write.finish().as_ref(), expected, "{bytes:?}");
    }
}

#[test]
fn a_document_at_the_result_source_bound_prints_its_maximal_json_escapes() {
    use crate::jig::render::document::{self, Document};
    let task = fixtures::document_at_result_source_bound();
    let printed =
        document::print(Document::Task(&task, None), true, &crate::limits::tools(), &crate::root::SHELL_PARTS);

    assert_eq!(printed.status, 0, "{:?}", printed.stderr);
    assert!(skein_lib::len_u64(printed.stdout.len()) > u64::from(fixtures::RESULT_SOURCE_BYTES));
    assert!(skein_lib::bytes::find(&printed.stdout, br"\u0000").is_some(), "control text is JSON escaped");
}

#[test]
fn an_unknown_run_watch_reads_the_authorized_ended_task_before_answering() {
    use jig_client::contract as c;
    let task = fixtures::ended_task(c::Phase::Done);
    let ending =
        c::Ending::Task(Box::new(c::ChipEnding::Done(c::ResultValue::Report(fixtures::document_text(b"finished")))));
    for argv in [fixtures::CHAT_CALL, fixtures::TASK_CALL] {
        for json in [false, true] {
            for end_first in [false, true] {
                let argv = fixtures::extended(argv, if argv == fixtures::TASK_CALL { &["--run"] } else { &[] });
                let argv = fixtures::extended(argv.as_slice(), if json { &["--json"] } else { &[] });
                let (mut root, call) = fixtures::read_call(argv.as_slice());
                let page = if argv.get(0) == Some(&"chat") {
                    fixtures::kept_conversation()
                } else {
                    fixtures::ended_task_result(task.clone(), ending.clone())
                };
                if end_first {
                    root.end(call, &fixtures::run_watch(), c::WatchEnd::Unknown);
                    assert!(root.answer(call).is_none(), "Unknown is not proof of completion");
                }
                root.serve(call, page);
                if !end_first {
                    root.end(call, &fixtures::run_watch(), c::WatchEnd::Unknown);
                }
                assert!(root.answer(call).is_none(), "authorized task read still pending");
                root.serve(call, fixtures::ended_task_result(task.clone(), ending.clone()));
                let answer = root.answer(call).expect("verified terminal answer");
                assert_eq!(answer.status, 0);
                assert!(answer.stderr.is_empty());
                if argv.get(0) == Some(&"chat") {
                    for words in fixtures::KEPT_TURNS {
                        assert!(skein_lib::bytes::find(&answer.stdout, words).is_some());
                    }
                }
                if argv.get(0) == Some(&"task") {
                    let plain = fixtures::extended(fixtures::TASK_CALL, if json { &["--json"] } else { &[] });
                    let expected = fixtures::read_answer(
                        plain.as_slice(),
                        fixtures::ended_task_result(task.clone(), ending.clone()),
                    );
                    assert_eq!(answer.stdout, expected.stdout, "no run added to the ended task");
                } else {
                    assert!(skein_lib::bytes::find(&answer.stdout, br#""run":"#).is_none());
                }
            }
        }
    }
}

#[test]
fn an_unknown_run_watch_does_not_turn_missing_or_live_history_into_success() {
    use jig_client::contract as c;
    let mut wrong = fixtures::ended_task(c::Phase::Done);
    wrong.chip.task += 1;
    for page in [
        ReadResult::None(ReadNone::Unknown),
        ReadResult::None(ReadNone::Refused),
        ReadResult::None(ReadNone::Gone),
        fixtures::task_result(fixtures::goal(fixtures::TASK, fixtures::waiting_on_me())),
        fixtures::task_result(wrong),
    ] {
        let (mut root, call) = fixtures::read_call(fixtures::CHAT_CALL);
        root.serve(call, fixtures::kept_conversation());
        root.end(call, &fixtures::run_watch(), c::WatchEnd::Unknown);
        root.serve(call, page);
        let answer = root.answer(call).expect("invalid fallback refused");
        assert_eq!(answer.status, 2);
        assert!(answer.stdout.is_empty());
    }
}

#[test]
fn a_closed_chat_fills_its_conversation_across_activity_pages() {
    use jig_client::contract as c;
    for extra in [&[][..], &["--before", "1122"][..]] {
        for json in [false, true] {
            let argv = fixtures::extended(fixtures::CHAT_CALL, extra);
            let argv = fixtures::extended(argv.as_slice(), if json { &["--json"] } else { &[] });
            let (mut root, call) = fixtures::read_call(argv.as_slice());
            let ReadResult::Value(c::ReadValue::Activity(page)) = fixtures::kept_conversation() else {
                panic!("conversation fixture")
            };
            for index in [1, 0] {
                let mut rows = skein_lib::List::with_capacity(1);
                rows.push(page.rows.get(index).expect("two kept turns").clone()).expect("one page row");
                root.serve(
                    call,
                    ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
                        rows,
                        cut: false,
                        before: if index == 1 { Some(fixtures::cursor()) } else { None },
                        after: None,
                    }))),
                );
                if index == 1 {
                    root.end(call, &fixtures::run_watch(), c::WatchEnd::SubjectEnded);
                    assert!(root.answer(call).is_none(), "older activity still pending");
                }
            }
            let task = fixtures::goal(fixtures::TASK, fixtures::waiting_on_me());
            let words = task.spec.specification.words.clone();
            root.serve(call, fixtures::task_result(task));
            let answer = root.answer(call).expect("whole conversation window answered");
            assert!(skein_lib::bytes::find(&answer.stdout, words.bytes()).is_some(), "the joined page holds the start");
            assert_eq!(answer.status, 0);
            let mut previous = None;
            for words in fixtures::KEPT_TURNS {
                let at = skein_lib::bytes::find(&answer.stdout, words).expect("kept turn printed");
                if let Some(previous) = previous {
                    assert!(previous < at);
                }
                previous = Some(at);
            }
        }
    }
}

#[test]
fn a_closed_chat_does_not_replace_an_activity_refusal_with_an_empty_conversation() {
    use jig_client::contract as c;
    let (mut root, call) = fixtures::read_call(fixtures::CHAT_CALL);
    root.end(call, &fixtures::run_watch(), c::WatchEnd::SubjectEnded);
    root.serve(call, ReadResult::None(ReadNone::Unknown));
    let answer = root.answer(call).expect("missing activity refused");
    assert_eq!(answer.status, 2);
    assert!(answer.stdout.is_empty());
}

#[test]
fn budget_held_owner_tasks_and_inbox_rows_share_the_recovery_words() {
    use jig_client::contract as c;
    let mut latest = fixtures::chat_at(fixtures::TASK, c::RunStage::Idle, None);
    let mut task = fixtures::task_in(&mut latest).clone();
    task.chip.phase = c::Phase::Held;
    let c::ChipPhaseFacts { phase, .. } = task.chip.details.as_mut();
    *phase = c::ChipPhase::Held { reason: c::HoldCategory::Budget, revision: fixtures::HOLD };
    task.hold = Some(Box::new(c::ChipHold {
        placed: None,
        words: None,
        circle: None,
        account: None,
        source: None,
        reason: c::HoldCategory::Budget,
        revision: fixtures::HOLD,
        before: c::PriorPhase::Active(c::RunStage::Idle),
        escalation: None,
        tries: c::FailureTries { transient: 0, permanent: 0, run: 0, agent: 0, lost: 0, invalid: 0, infrastructure: 0 },
        hold_wait_since: None,
    }));
    let (mut page, mut watched) = fixtures::owner_first_window(1, false);
    page.rows.get_mut(0).unwrap().task = c::TaskLink::Live(task.chip.clone());
    watched.needs = page.rows.clone();
    for (argv, result) in [
        (fixtures::TASK_CALL, fixtures::task_result(task)),
        (fixtures::INBOX_CALL, ReadResult::Value(c::ReadValue::Inbox(Box::new(page)))),
    ] {
        let (mut root, call) = fixtures::read_call(argv);
        root.serve(call, result);
        if argv == fixtures::INBOX_CALL {
            root.serve(call, fixtures::inbox_rows(c::InboxReadGroup::Updates, 0, false));
            root.deliver_subject(&fixtures::inbox_watch(), c::Delivery::Inbox(Box::new(watched.clone())));
        }
        let answer = root.answer(call).expect("held task or inbox answered");
        assert_eq!(answer.status, 0);
        assert!(skein_lib::bytes::find(&answer.stdout,
            b"Insufficient activation budget. A release alone holds it again: if a proposal to give task 41 more budget waits for you, accept it, then release it; otherwise close it, and start the work again once your pool has room: closing an open chat makes some.").is_some(), "{:?}", answer.stdout);
    }
}

#[test]
fn placed_holds_print_ownership_scope_permission_and_json_facts() {
    use jig_client::contract as c;
    for (owner, may_lift, lifted, mode, scope, owner_words, permission) in [
        (
            c::HoldOwner::Party { person: 3 },
            true,
            false,
            c::HoldMode::Stop,
            c::HoldScope::Subtree { task: 41 },
            "person 3",
            "you may lift it",
        ),
        (
            c::HoldOwner::Party { person: 3 },
            false,
            false,
            c::HoldMode::Stop,
            c::HoldScope::Subtree { task: 41 },
            "person 3",
            "only person 3, or a role above theirs, may release it",
        ),
        (
            c::HoldOwner::Party { person: fixtures::PARTY },
            true,
            false,
            c::HoldMode::Stop,
            c::HoldScope::Subtree { task: 41 },
            "you",
            "you may lift it",
        ),
        (
            c::HoldOwner::Task { task: 9 },
            false,
            false,
            c::HoldMode::Stop,
            c::HoldScope::Subtree { task: 41 },
            "task 9",
            "only task 9 or a task above it may release it",
        ),
        (
            c::HoldOwner::Task { task: 9 },
            true,
            true,
            c::HoldMode::Drain,
            c::HoldScope::Project,
            "task 9",
            "you may lift it",
        ),
    ] {
        check_placed_hold(owner, may_lift, lifted, mode, scope, owner_words, permission);
    }
}
fn check_placed_hold(
    owner: jig_client::contract::HoldOwner,
    may_lift: bool,
    lifted: bool,
    mode: jig_client::contract::HoldMode,
    scope: jig_client::contract::HoldScope,
    owner_words: &str,
    permission: &str,
) {
    use jig_client::contract as c;
    {
        let mut task = fixtures::offered(&[c::ActKind::Release]);
        let placed = c::PlacedHold {
            number: 12,
            owner,
            mode,
            scope,
            reason: b"Pause for review".as_slice().into(),
            placed_at: skein_lib::Wall::EPOCH,
            revision: c::Revision { value: 1 },
            lifted,
            may_lift,
        };

        task.hold = Some(Box::new(c::ChipHold {
            placed: Some(placed.clone()),
            words: None,
            circle: None,
            account: None,
            source: None,
            reason: c::HoldCategory::Placed { hold: 12 },
            revision: 7,
            before: c::PriorPhase::Waiting,
            escalation: None,
            tries: c::FailureTries {
                transient: 0,
                permanent: 0,
                run: 0,
                agent: 0,
                lost: 0,
                invalid: 0,
                infrastructure: 0,
            },
            hold_wait_since: None,
        }));

        let text = fixtures::read_answer(fixtures::TASK_CALL, fixtures::task_result(task.clone()));
        let scope_words = match scope {
            c::HoldScope::Subtree { .. } => "task 41 and below",
            c::HoldScope::Project => "project shop",
        };
        let mode_words = match mode {
            c::HoldMode::Stop => "stop",
            c::HoldMode::Drain => "drain",
        };
        let lifted_words = if lifted { " · lifted" } else { "" };
        let expected = hold_words(&[
            "\nhold: 12 · ",
            mode_words,
            " · ",
            scope_words,
            " · placed by ",
            owner_words,
            " at 1970-01-01 00:00 UTC · revision 1",
            lifted_words,
            " · ",
            permission,
            "\nhold reason: Pause for review",
        ]);
        assert!(skein_lib::bytes::find(&text.stdout, &expected).is_some());
        assert_eq!(skein_lib::bytes::find(&text.stdout, b"  hold lift 12 --rev 1 --with-tasks\n").is_some(), may_lift);
        if may_lift {
            assert!(
                skein_lib::bytes::find(&text.stdout, b"  task release").unwrap()
                    < skein_lib::bytes::find(&text.stdout, b"  hold lift").unwrap()
            );
        }
        let json = fixtures::read_answer(&["task", "show", "41", "--json"], fixtures::task_result(task));
        let owner_json = match owner {
            c::HoldOwner::Party { person: 3 } => r#"{"person":3}"#,
            c::HoldOwner::Party { person: fixtures::PARTY } => r#"{"person":73}"#,
            c::HoldOwner::Task { task: 9 } => r#"{"task":9}"#,
            c::HoldOwner::Party { .. } | c::HoldOwner::Task { .. } => panic!("test owner"),
        };
        let scope_json = match scope {
            c::HoldScope::Subtree { .. } => r#"{"task":41}"#,
            c::HoldScope::Project => r#""project""#,
        };
        let expected = hold_words(&[
            r#""placed":{"hold":12,"owner":"#,
            owner_json,
            r#","mode":""#,
            mode_words,
            r#"","scope":"#,
            scope_json,
            r#","reason":"Pause for review","placed_at":0,"revision":1,"lifted":"#,
            if lifted { "true" } else { "false" },
            r#","may_lift":"#,
            if may_lift { "true" } else { "false" },
            "}",
        ]);
        assert!(skein_lib::bytes::find(&json.stdout, &expected).is_some());
    }
}

fn hold_words(parts: &[&str]) -> Box<[u8]> {
    let mut size = 0_usize;
    for part in parts {
        size = size.checked_add(part.len()).expect("test words fit");
    }
    let mut writer = skein_lib::Writer::new(size);
    for part in parts {
        writer.put(part.as_bytes()).unwrap();
    }
    writer.finish()
}

#[test]
fn a_too_linked_read_names_its_join_bound() {
    // Small's bound, carried as a refusal fact rather than inferred by the renderer.
    const JOINS: u32 = 4;
    for call in [fixtures::TASK_CALL, fixtures::PROPOSAL_CALL] {
        for (extra, expected) in [
            (&[][..], b"join limit: more than 4 per read\n".as_slice()),
            (&["--json"][..], br#"{"error":"join limit: more than 4 per read"}"#.as_slice()),
        ] {
            let argv = fixtures::extended(call, extra);
            let (mut root, call) = fixtures::read_call(argv.as_slice());
            root.serve(call, ReadResult::None(ReadNone::TooLinked { joins: JOINS }));
            let answer = root.answer(call).expect("join refusal is terminal");
            assert_eq!(answer.status, 1);
            assert_eq!(answer.stderr.as_ref(), expected);
            assert!(answer.stdout.is_empty());
        }
    }
}

#[test]
fn connector_hold_words_reach_ctl_text_and_json_with_an_explicit_uncertainty_decision() {
    use jig_client::contract as c;
    for (reason, words, uncertain) in [
        (c::HoldCategory::EffectFailed, b"open pull request acme/app: forge refused permission".as_slice(), false),
        (c::HoldCategory::Uncertain { entry: 11 }, b"open pull request acme/app: outcome uncertain", true),
        (c::HoldCategory::Procedure, b"review delegate lacks executor authority", false),
    ] {
        for json in [false, true] {
            let (_, _, mut task) = fixtures::task_read();
            task.chip.phase = c::Phase::Held;
            task.hold = Some(Box::new(c::ChipHold {
                placed: None,
                words: Some(c::DocumentText::complete(c::Text::new(Box::from(words), 64).expect("account fits"))),
                circle: None,
                account: None,
                source: None,
                reason,
                revision: fixtures::HOLD,
                before: c::PriorPhase::Active(c::RunStage::Idle),
                escalation: None,
                tries: c::FailureTries {
                    transient: 0,
                    permanent: 0,
                    run: 0,
                    agent: 0,
                    lost: 0,
                    invalid: 0,
                    infrastructure: 0,
                },
                hold_wait_since: None,
            }));
            let argv = fixtures::extended(fixtures::TASK_CALL, if json { &["--json"] } else { &[] });
            let printed = fixtures::read_answer(argv.as_slice(), fixtures::task_result(task));
            assert_eq!(printed.status, 0);
            assert!(skein_lib::bytes::find(&printed.stdout, words).is_some(), "{:?}", printed.stdout);
            if json {
                assert!(skein_lib::bytes::find(&printed.stdout, br#""words":"#).is_some());
            } else {
                assert!(skein_lib::bytes::find(&printed.stdout, b"task cancel 41 REASON").is_some());
                assert_eq!(skein_lib::bytes::find(&printed.stdout, b"--again").is_some(), uncertain);
            }
        }
    }
}

#[test]
fn task_json_includes_only_supplied_retry_reasons() {
    use jig_client::contract as c;
    const REASON_PREFIX_BYTES: u32 = 5; // The expected prefix, `pull:`.
    for (retry, room, expected) in [
        (c::RetryNotice::OwnerFailed { class: c::HoldFailure::Permanent, count: 2, allowance: 3,
            reason: Some(fixtures::document_text(b"pull: unavailable")) },
            crate::limits::TEXT, br#""retry":{"owner_failed":{"class":"permanent","count":2,"reason":{"bytes":"pull: unavailable","cut":false},"allowance":3}}"#.as_slice()),
        (c::RetryNotice::Failed { class: c::FailureClass::Temporary, count: 2, allowance: 3,
            reason: Some(fixtures::document_text(b"pull: unavailable")) },
            crate::limits::TEXT, br#""retry":{"failed":{"class":"temporary","count":2,"reason":{"bytes":"pull: unavailable","cut":false},"allowance":3}}"#),
        (c::RetryNotice::Refused { count: 2, reason: Some(fixtures::document_text(b"pull: unavailable")) },
            crate::limits::TEXT, br#""retry":{"refused":{"count":2,"reason":{"bytes":"pull: unavailable","cut":false}}}"#),
        (c::RetryNotice::Refused { count: 2, reason: None },
            crate::limits::TEXT, br#""retry":{"refused":{"count":2}}"#),
        (c::RetryNotice::Refused { count: 2, reason: Some(fixtures::document_text(b"")) },
            crate::limits::TEXT, br#""retry":{"refused":{"count":2,"reason":{"bytes":"","cut":false}}}"#),
        (c::RetryNotice::Refused { count: 2, reason: Some(fixtures::document_text(b"pull: unavailable")) },
            REASON_PREFIX_BYTES, br#""retry":{"refused":{"count":2,"reason":{"bytes":"pull:","cut":false}}}"#),
    ] {
        let (_, _, mut task) = fixtures::task_read();
        task.chip.details.details.retry = Some(retry);
        let (mut root, call) = fixtures::read_call(fixtures::TASK_JSON_CALL);
        root.limits.tools.text = room;
        root.serve(call, fixtures::task_result(task));
        let printed = root.answer(call).expect("JSON task answered");
        assert_eq!(printed.status, 0);
        assert!(skein_lib::bytes::find(&printed.stdout, expected).is_some(), "{printed:?}");
    }
}

#[test]
fn empty_account_wait_names_claude_login_path() {
    use jig_client::contract as c;
    for model in [Some(b"gpt-6.1-sol".as_slice()), None] {
        let (mut root, call, mut task) = fixtures::task_read();
        root.limits.tools.program_login = b"temper program-login --config BOX --data STORE --cache SCRATCH";
        task.llm = match model {
            Some(model) => Some(c::LlmChoice {
                later: None,
                account: None,
                main: Some(c::ModelEffort {
                    model: c::Text::new(Box::from(model), 32).unwrap(),
                    effort: None,
                    speed: None,
                }),
                subagents: Some(skein_lib::List::with_capacity(0)),
            }),
            None => None,
        };
        task.kept_account = None;
        task.run_wait = Some(c::TaskRunWait::Account { account: None, source: None, why: c::TaskWaitWhy::Empty });
        let program_login = root.limits.tools.program_login;
        root.serve(call, fixtures::task_result(task));
        let answer = root.answer(call).expect("empty-account task answered");
        assert_eq!(answer.status, 0);
        assert!(answer.stderr.is_empty());
        assert!(skein_lib::bytes::find(&answer.stdout, b"\nnext run:\n  no account serving this work yet").is_some());
        assert!(skein_lib::bytes::find(&answer.stdout, b"account unknown").is_none());
        assert_eq!(skein_lib::bytes::find(&answer.stdout, b"main model: gpt-6.1-sol").is_some(), model.is_some());
        for words in [
            "Claude Code: account declare PROVIDER claude_code NAME --key KEY, then temper program-login --config BOX --data STORE --cache SCRATCH NAME",
            "skip program-login if NAME's directory is already signed in; then account list and account verify ACCOUNT --source program",
            "provider sign-in, where offered: account connect PROVIDER --key KEY",
            "API key, where offered: account add-key PROVIDER FILE --key KEY",
            "without an explicit model, a usable account may select another offered model",
        ] {
            assert!(skein_lib::bytes::find(&answer.stdout, words.as_bytes()).is_some(), "missing {words}");
        }
        fixtures::wait_commands(
            &answer.stdout,
            &[
                "account connect PROVIDER --key KEY",
                "account add-key PROVIDER FILE --key KEY",
                "account declare PROVIDER claude_code NAME --key KEY",
                "account list",
                "account verify ACCOUNT --source program",
                "temper program-login --config BOX --data STORE --cache SCRATCH NAME",
            ],
            program_login,
        );
        assert!(next_run_line(&answer.stdout).starts_with(b"  no account serving this work yet"));
    }
}

#[test]
fn an_empty_wait_naming_its_account_keeps_its_words() {
    use jig_client::contract as c;
    let mut task = fixtures::goal(fixtures::TASK, c::WaitsOn::Nothing);
    task.run_wait = Some(c::TaskRunWait::Account { account: Some(43), source: None, why: c::TaskWaitWhy::Empty });
    let answer = fixtures::read_answer(fixtures::TASK_CALL, fixtures::task_result(task));
    assert_eq!(answer.status, 0);
    assert!(skein_lib::bytes::find(&answer.stdout, b"\nnext run: account 43 source unknown: empty\n").is_some());
    assert!(skein_lib::bytes::find(&answer.stdout, b"\nwaiting on: Nothing awaited\n").is_some());
}

#[test]
fn no_account_keeps_its_run_wait_and_names_its_account_wait_in_json() {
    use jig_client::contract as c;
    let mut task = fixtures::goal(fixtures::TASK, c::WaitsOn::Nothing);
    task.run_wait = Some(c::TaskRunWait::Account { account: None, source: None, why: c::TaskWaitWhy::Empty });
    let answer = fixtures::read_answer(fixtures::TASK_JSON_CALL, fixtures::task_result(task));
    assert_eq!(answer.status, 0);
    assert!(
        skein_lib::bytes::find(
            &answer.stdout,
            br#""run_wait":{"account":{"account":null,"source":null,"why":"empty"}}"#
        )
        .is_some()
    );
    let json = crate::jig::json::document_depth(&answer.stdout, 32).expect("task JSON document");
    let wait = json.member(0, b"waits_on").expect("task wait member");
    let wait = json.token(wait).expect("task wait token");
    assert_eq!(wait.kind, skein_json::Kind::String);
    assert_eq!(json.text(wait), Some(b"account".as_slice()));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table keeps every wait cause and its commands; client/ctl/results.md, 1"
)]
fn task_waits_explain_the_next_act_after_the_code_line() {
    use jig_client::contract::{self as c, TaskRunWait as W, TaskSourceState as S, TaskWaitWhy as R};
    let rows: &[(W, &str, &[&str])] = &[
        (
            W::Account { account: None, source: None, why: R::Empty },
            "  no account serving this work yet (shown model: chosen)",
            &[],
        ),
        (
            W::Account { account: Some(43), source: Some(17), why: R::Host },
            "  its login isn't signed in on a host: temper program-login --config CONFIG --data DATA --cache CACHE NAME, then account verify 43 --source program",
            &[
                "temper program-login --config CONFIG --data DATA --cache CACHE NAME",
                "account verify 43 --source program",
            ],
        ),
        (
            W::Account { account: Some(43), source: Some(17), why: R::Source(S::Limited { until: None }) },
            "  its account is limited: account retry 43",
            &["account retry 43"],
        ),
        (
            W::Account { account: Some(43), source: Some(17), why: R::Source(S::NeedsSignIn) },
            "  its account needs sign-in: account connect PROVIDER --key KEY",
            &["account connect PROVIDER --key KEY"],
        ),
        (
            W::Account { account: Some(43), source: Some(17), why: R::Source(S::Refused) },
            "  its account's source was refused: account replace-key 43 FILE",
            &["account replace-key 43 FILE"],
        ),
        (
            W::Account { account: Some(43), source: Some(17), why: R::Source(S::Moving) },
            "  its account is moving out",
            &[],
        ),
        (
            W::Account { account: Some(43), source: Some(17), why: R::Source(S::Later { until: None }) },
            "  its account will be retried later",
            &[],
        ),
        (
            W::Account { account: Some(43), source: Some(17), why: R::Source(S::Misconfigured) },
            "  its account's source is misconfigured",
            &[],
        ),
        (
            W::Account {
                account: Some(43),
                source: Some(17),
                why: R::Source(S::Unloaded { at: c::AccountPlace::File, why: c::AccountUnread::Unreadable }),
            },
            "  its account's source could not be loaded",
            &[],
        ),
        (
            W::Account { account: Some(43), source: Some(17), why: R::Source(S::Cancelled) },
            "  its account's source was cancelled",
            &[],
        ),
        (
            W::Account { account: Some(43), source: Some(17), why: R::Source(S::Closing) },
            "  its account's source is closing",
            &[],
        ),
        (
            W::Account { account: Some(43), source: Some(17), why: R::Invalid(c::AccountWhy::Provider) },
            "  its account cannot serve this work: provider",
            &[],
        ),
        (W::Credential, "  it needs a credential from its forge: forge list", &["forge list"]),
        (W::Host, "  no host has room, or none is connected; it starts when one does", &[]),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Turns { charter: 3 }),
                figures: Some(c::Figures { required: 100_000, offered: 800 }),
            }),
            "  no worker can take this: its charter asks 100000 turns, and the largest worker takes 800",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds { kind: c::HostKind::Worker, why: None, figures: None }),
            "  no worker can take this: each falls short of another bound its charter asks",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Hello {
                kind: c::HostKind::Worker,
                at: skein_lib::Wall::from_nanos(38_520_000_000_000),
                why: c::HelloRefusal::Agent { why: c::AgentShortfall::Turns { charter: 3 } },
                figures: Some(c::Figures { required: 100_000, offered: 800 }),
            }),
            "  no worker can take this: charter 3 asks 100000 turns, and the worker refused at 10:42 takes 800",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Hello {
                kind: c::HostKind::Worker,
                at: skein_lib::Wall::EPOCH,
                why: c::HelloRefusal::Agent { why: c::AgentShortfall::Checks { charter: 3 } },
                figures: None,
            }),
            "  its host refused this start: refused, worker refused at 00:00: agent check timeout exceeds charter 3 reserve_time; see temper help settings for held revisions",
            &["temper help settings"],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Time { charter: 3 }),
                figures: Some(c::Figures { required: 7_200_000, offered: 3_600_000 }),
            }),
            "  no worker can take this: its charter asks 7200000 ms a run, and the largest worker takes 3600000 ms",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Waiting { charter: 3 }),
                figures: Some(c::Figures { required: 1_800_000, offered: 600_000 }),
            }),
            "  no worker can take this: its charter asks 1800000 ms of waiting, and the largest worker takes 600000 ms",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Checks { charter: 3 }),
                figures: Some(c::Figures { required: 300_000, offered: 600_000 }),
            }),
            "  no worker can take this: its charter keeps 300000 ms for checks, and the quickest worker's checks take 600000 ms",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Window { charter: 3, model: 1 }),
                figures: Some(c::Figures { required: 200_000, offered: 128_000 }),
            }),
            "  no worker can take this: its charter's model at position 1 asks a window of 200000 tokens, and the largest worker takes 128000",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Output { charter: 3, model: 1 }),
                figures: Some(c::Figures { required: 64000, offered: 32000 }),
            }),
            "  no worker can take this: its charter's model at position 1 asks 64000 output tokens, and the largest worker takes 32000",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Spend),
                figures: Some(c::Figures { required: 5000, offered: 2000 }),
            }),
            "  no worker can take this: a run here may spend 50.00, and the largest worker takes 20.00",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Message),
                figures: Some(c::Figures { required: 65536, offered: 16384 }),
            }),
            "  no worker can take this: a message here may be 65536 bytes, and the largest worker takes 16384",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Inbox),
                figures: Some(c::Figures { required: 12, offered: 8 }),
            }),
            "  no worker can take this: a start here sends 12 messages, and the largest worker takes 8",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Unacknowledged),
                figures: Some(c::Figures { required: 64, offered: 32 }),
            }),
            "  no worker can take this: a run here keeps 64 turns unacknowledged, and the largest worker takes 32",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Engine,
                why: Some(c::AgentShortfall::Turns { charter: 3 }),
                figures: Some(c::Figures { required: 100_000, offered: 800 }),
            }),
            "  the engine's own host can't take this: its charter asks 100000 turns, and it takes 800",
            &[],
        ),
        (
            W::Refused(c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Turns { charter: 3 }),
                figures: None,
            }),
            "  no worker can take this. agent turns too few for charter 3",
            &[],
        ),
    ];
    for &(wait, explanation, commands) in rows {
        let (mut root, call, mut task) = fixtures::task_read();
        task.llm = Some(c::LlmChoice {
            later: None,
            account: None,
            main: Some(c::ModelEffort {
                model: c::Text::new(Box::from(*b"chosen"), 32).unwrap(),
                effort: None,
                speed: None,
            }),
            subagents: Some(skein_lib::List::with_capacity(0)),
        });
        task.run_wait = Some(wait);
        let program_login = root.limits.tools.program_login;
        root.serve(call, fixtures::task_result(task));
        let answer = root.answer(call).expect("read answered");
        let line = next_run_line(&answer.stdout);
        fixtures::wait_commands(line, commands, program_login);
        assert_eq!(line, explanation.as_bytes(), "{wait:?}");
    }
}

#[test]
fn waits_about_to_end_add_no_explanation_line() {
    use jig_client::contract::{TaskRunWait as W, TaskSourceState as S, TaskWaitWhy as R};
    for why in [R::Refreshing, R::Source(S::Asking), R::Source(S::Granted)] {
        let (mut root, call, mut task) = fixtures::task_read();
        task.run_wait = Some(W::Account { account: Some(43), source: Some(17), why });
        root.serve(call, fixtures::task_result(task));
        let answer = root.answer(call).expect("read answered");
        let line = next_run_line(&answer.stdout);
        assert!(line.starts_with(b"waiting on:"));
    }
}

fn next_run_line(bytes: &[u8]) -> &[u8] {
    let code = skein_lib::bytes::find(bytes, b"\nnext run:").expect("code line retained");
    let after = code.checked_add(1).unwrap();
    let newline = skein_lib::bytes::find_from(bytes, b"\n", after).expect("code line ends");
    let start = newline.checked_add(1).unwrap();
    let end = skein_lib::bytes::find_from(bytes, b"\n", start).expect("following line ends");
    bytes.get(start..end).unwrap()
}

#[test]
fn a_worker_wait_keeps_its_worker_and_window_in_text_and_json() {
    use jig_client::contract as c;
    for (argv, expected) in [
        (fixtures::TASK_JSON_CALL, br#""run_wait":{"worker":{"worker":2,"until":63600000000001}}"#.as_slice()),
        (fixtures::TASK_CALL, b"next run: waiting for worker 2 to return, until 63600000000001".as_slice()),
    ] {
        let mut task = fixtures::goal(fixtures::TASK, c::WaitsOn::Nothing);
        task.run_wait =
            Some(c::TaskRunWait::Worker { worker: 2, until: skein_lib::Wall::from_nanos(63_600_000_000_001) });
        let answer = fixtures::read_answer(argv, fixtures::task_result(task));
        assert!(skein_lib::bytes::find(&answer.stdout, expected).is_some(), "{:?}", answer.stdout);
    }
}

#[test]
fn ctl_names_a_wait_hold_and_prints_its_words_when_supplied() {
    use jig_client::contract as c;
    const WORDS: &[u8] = b"Waited 24 h for news since 2026-11-24T06:07Z: subscription 3. Held since 2026-11-25T06:07Z. Release it to wait again, or amend or cancel it.";
    for (words, expected) in [(None, b"A wait passed its bound".as_slice()), (Some(WORDS), WORDS)] {
        let (_, _, task) = fixtures::task_read();
        let mut task = fixtures::held_task(task, c::HoldCategory::Waited);
        task.hold.as_mut().unwrap().words = match words {
            Some(words) => Some(c::DocumentText::complete(c::Text::new(words.into(), 1024).expect("hold words fit"))),
            None => None,
        };
        let printed = fixtures::read_answer(fixtures::TASK_CALL, fixtures::task_result(task));
        assert_eq!(printed.status, 0);
        assert!(skein_lib::bytes::find(&printed.stdout, expected).is_some(), "{:?}", printed.stdout);
    }
}
