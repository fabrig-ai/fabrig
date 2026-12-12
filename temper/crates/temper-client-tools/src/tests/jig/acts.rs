use crate::tests::fixtures;
use jig_client::contract as c;
#[test]
fn a_message_under_a_name_sends_it_as_the_engine_key() {
    let (root, call) = fixtures::message();
    assert_eq!(root.sent_name(call), Some(fixtures::named("port-answer")));
}
#[test]
fn a_message_prints_the_task_that_took_the_words() {
    const FIRST_MESSAGE: u64 = 1;
    for (task, expected) in [
        (fixtures::TASK, b"done: task 41, message\n".as_slice()),
        (fixtures::OTHER_TASK, b"done: task 42, message\n".as_slice()),
    ] {
        let (mut root, call) = fixtures::message();
        root.done(call, c::Outcome::Document(c::DocumentOutcome::Said { task, message: FIRST_MESSAGE }));
        let answer = root.answer(call).expect("answered once durable");
        assert_eq!((answer.status, answer.stdout.as_ref()), (0, expected));
    }
}
#[test]
fn an_act_without_key_draws_one() {
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let call = root.submit(fixtures::STOP_CALL);
    root.serve(call, fixtures::task_result(fixtures::offered(&[c::ActKind::Stop])));
    assert_eq!(root.sent_name(call), Some(*root.saved.get(&call).expect("drawn key saved")));
    let jig_client::Ask::Jig(ask) = &root.sends[&call].2 else { panic!("sent a jig stop") };
    let c::Ask::Stop { task: 41, reason, .. } = ask.as_ref() else { panic!("stops task 41") };
    assert_eq!(reason.bytes(), b"Parking the task");
}
#[test]
fn a_message_not_offered_reaches_the_engine_and_suggests_amending() {
    let json = fixtures::json_message();
    for (argv, expected) in [
        (
            fixtures::MESSAGE_CALL,
            b"task message: task 41 takes no words; to direct it, amend it: task amend 41 --spec FILE REASON\n"
                .as_slice(),
        ),
        (
            json.as_slice(),
            br#"{"operation":"message","outcome":{"refused":{"refusal":"not_offered","at":null}},"task":41,"to":null}"#
                .as_slice(),
        ),
    ] {
        let mut root = fixtures::signed_in(fixtures::PARTY);
        let call = root.submit(argv);
        root.serve(call, fixtures::task_result(fixtures::offered(&[])));
        assert!(root.sent_name(call).is_some());
        root.answered(call, c::Answer::Refused { refusal: c::Refusal::NotOffered, at: None });
        let answer = root.answer(call).expect("engine refused");
        assert_eq!((answer.status, answer.stderr.as_ref()), (2, expected));
    }
}
#[test]
fn an_engine_key_conflict_exits_2() {
    let (mut root, call) = fixtures::message();
    root.answered(call, c::Answer::Refused { refusal: c::Refusal::KeyConflict, at: None });
    assert_eq!(root.answer(call).expect("engine refused").status, 2);
}
#[test]
fn held_exits_1_with_nothing_sent() {
    let (mut root, _) = fixtures::message();
    let call = root.submit(fixtures::OTHER_MESSAGE);
    root.serve(call, fixtures::task_result(fixtures::offered(&[c::ActKind::Message])));
    assert_eq!((root.answer(call).expect("held answered").status, root.sent_name(call)), (1, None));
}
#[test]
fn chat_prints_the_task_it_made() {
    let (mut root, call) = fixtures::send_chat(fixtures::CHAT_BUDGET, fixtures::SEED, fixtures::EMPTY.into());
    let mut tasks = skein_lib::List::with_capacity(fixtures::KEPT);
    tasks.push(fixtures::TASK).expect("one task");
    root.done(call, c::Outcome::Made { what: c::Made::Tasks { tasks } });
    let answer = root.answer(call).expect("chat answered");
    assert_eq!((answer.status, answer.stdout.as_ref()), (0, b"done: task 41, chat\n".as_slice()));
}
#[test]
fn a_proposable_act_prints_to_whom() {
    let (mut root, call) =
        fixtures::send_chat(fixtures::CHAT_BUDGET + fixtures::OVER_BOUND, fixtures::SEED, fixtures::EMPTY.into());
    root.done(
        call,
        c::Outcome::Document(c::DocumentOutcome::Proposed {
            proposal: (c::ProposalKey { proposer: c::Proposer::Party(fixtures::PARTY), number: fixtures::PROPOSAL })
                .number,
            to: 9,
        }),
    );
    assert_eq!(root.answer(call).expect("proposed").stdout.as_ref(), b"proposed: p73/17, to role 9 in project 1\n");
}
#[test]
fn chat_checks_both_sides_of_its_bounds() {
    for (budget, expected) in [
        (fixtures::CHAT_BUDGET, b"create".as_slice()),
        (fixtures::CHAT_BUDGET + fixtures::OVER_BOUND, b"propose".as_slice()),
        (fixtures::CHAT_CEILING, b"propose".as_slice()),
        (fixtures::CHAT_CEILING + fixtures::OVER_BOUND, b"refused".as_slice()),
    ] {
        let (mut root, call) = fixtures::send_chat(budget, fixtures::SEED, fixtures::EMPTY.into());
        let result = match root.sends.get(&call) {
            Some((_, _, jig_client::Ask::Jig(ask))) => {
                if let c::Ask::Create { .. } = ask.as_ref() {
                    b"create".as_slice()
                } else if let c::Ask::Propose { .. } = ask.as_ref() {
                    b"propose".as_slice()
                } else {
                    panic!("chat request")
                }
            }
            Some(_) => panic!("jig request"),
            None => {
                assert_eq!(root.answer(call).expect("refused locally").status, 1);
                b"refused".as_slice()
            }
        };
        assert_eq!(result, expected, "budget {budget}");
    }
}
#[test]
fn decide_sends_its_two_forms() {
    for (argv, expected) in [
        (
            fixtures::DECIDE_TASK_CALL,
            c::DecideOn::Proposal {
                running: None,
                proposal: c::ProposalKey { proposer: c::Proposer::Task(fixtures::TASK), number: fixtures::PROPOSAL },
                decision: c::Decision::Accepted,
            },
        ),
        (
            fixtures::DECIDE_ESCALATION_CALL,
            c::DecideOn::Escalation {
                task: fixtures::TASK,
                revision: c::Revision { value: fixtures::HOLD },
                decision: c::Decision::Released { again: None },
            },
        ),
    ] {
        let (root, call) = fixtures::send_act(argv, fixtures::SEED, fixtures::EMPTY.into());
        let (_, _, ask) = root.sends.get(&call).expect("decision sent");
        assert_eq!(
            ask,
            &jig_client::Ask::Jig(Box::new(c::Ask::Decide { project: fixtures::PROJECT, on: expected })),
            "{argv:?}"
        );
    }
}

#[test]
fn each_kept_request_prints_its_operation_without_keys() {
    for (records, json, expected) in [
        (fixtures::restored_message(fixtures::PARTY), false, b"kept: message, done: task 41, message\n".as_slice()),
        (
            fixtures::restored_message(fixtures::PARTY),
            true,
            b"{\"operation\":\"message\",\"outcome\":{\"done\":{\"document\":{\"amended\":{\"task\":9}}}}}\n"
                .as_slice(),
        ),
        (fixtures::kept(fixtures::RESTORED_PREFIX), false, b"kept: stop, done: task 41, stop\n".as_slice()),
        (
            fixtures::kept(fixtures::RESTORED_PREFIX),
            true,
            b"{\"operation\":\"stop\",\"outcome\":{\"done\":{\"document\":{\"amended\":{\"task\":9}}}}}\n".as_slice(),
        ),
    ] {
        let mut root = fixtures::started_with(records, fixtures::SEED, json);
        root.deliver(c::Delivery::Me(Box::new(fixtures::me(fixtures::PARTY))));
        root.done(fixtures::EMPTY, c::Outcome::Document(c::DocumentOutcome::Amended { task: 9 }));
        assert_eq!(root.kept_lines.as_slice(), &[Box::<[u8]>::from(expected)], "{expected:?}");
    }
}
#[test]
fn a_kept_project_removal_prints_its_operation_and_outcome() {
    for json in [false, true] {
        let mut records = fixtures::restored_message(fixtures::PARTY);
        records.get_mut(0).expect("one restored ask").request.request =
            jig_client::Ask::Jig(Box::new(c::Ask::RemoveProject { project: 7, grace: None }));
        let mut root = fixtures::started_with(records, fixtures::SEED, json);
        root.deliver(c::Delivery::Me(Box::new(fixtures::me(fixtures::PARTY))));
        root.done(fixtures::EMPTY, c::Outcome::Document(c::DocumentOutcome::ProjectRemoved { project: 7 }));
        let expected = if json {
            b"{\"operation\":\"remove-project\",\"outcome\":{\"done\":{\"document\":{\"project_removed\":{\"project\":7}}}}}\n".as_slice()
        } else {
            b"kept: remove-project, deleted: project 7\n".as_slice()
        };
        assert_eq!(root.kept_lines.as_slice(), &[Box::<[u8]>::from(expected)]);
    }
}

#[test]
fn kept_counts_only_this_partys_unanswered_requests() {
    let mut root = fixtures::started(fixtures::restored_message(fixtures::PARTY));
    root.deliver(c::Delivery::Me(Box::new(fixtures::me(fixtures::PARTY))));
    assert_eq!(root.root.kept(), fixtures::KEPT);
    root.done(fixtures::EMPTY, c::Outcome::Document(c::DocumentOutcome::Amended { task: 9 }));
    assert_eq!(root.root.kept(), fixtures::EMPTY);
}
#[test]
fn another_partys_parked_name_is_held() {
    let mut root = fixtures::started(fixtures::restored_message(fixtures::OTHER_PARTY));
    root.deliver(c::Delivery::Me(Box::new(fixtures::me(fixtures::PARTY))));
    let call = root.submit(fixtures::MESSAGE_CALL);
    root.serve(call, fixtures::task_result(fixtures::offered(&[c::ActKind::Message])));
    assert_eq!(
        (root.answer(call).expect("held name answered").status, root.sent_name(call), root.root.kept()),
        (1, None, fixtures::EMPTY)
    );
}
#[test]
fn other_party_kept_lines_use_the_selected_format() {
    for (json, expected) in [
        (false, b"kept: 1 for party 74, unsent while it is not signed in here\n".as_slice()),
        (true, b"{\"party\":74,\"unsent\":1}\n".as_slice()),
    ] {
        let mut root = fixtures::started_with(fixtures::restored_message(fixtures::OTHER_PARTY), fixtures::SEED, json);
        root.deliver(c::Delivery::Me(Box::new(fixtures::me(fixtures::PARTY))));
        root.deliver(c::Delivery::Me(Box::new(fixtures::me(fixtures::PARTY))));
        assert_eq!(root.kept_lines.as_slice(), &[Box::<[u8]>::from(expected)], "json {json}");
    }
}
#[test]
fn a_named_chat_has_the_same_request_bytes_under_two_clocks() {
    let (first, a) = fixtures::send_chat(fixtures::CHAT_BUDGET, fixtures::SEED, fixtures::EMPTY.into());
    let (second, b) = fixtures::send_chat(fixtures::CHAT_BUDGET, fixtures::OTHER_SEED, fixtures::LATER);
    assert_eq!(
        fixtures::encoded(&first.sends.get(&a).expect("first chat").2),
        fixtures::encoded(&second.sends.get(&b).expect("second chat").2)
    );
}
#[test]
fn a_named_act_has_no_process_local_fields() {
    for argv in fixtures::ACT_CALLS {
        let (first, a) = fixtures::send_act(argv, fixtures::SEED, fixtures::EMPTY.into());
        let (second, b) = fixtures::send_act(argv, fixtures::OTHER_SEED, fixtures::LATER);
        let Some(first) = first.sends.get(&a) else { panic!("first act {argv:?}") };
        let Some(second) = second.sends.get(&b) else { panic!("second act {argv:?}") };
        assert_eq!(fixtures::encoded(&first.2), fixtures::encoded(&second.2), "{argv:?}");
    }
}
#[test]
fn changed_me_inputs_can_change_a_named_ask() {
    let (first, a) = fixtures::send_chat(fixtures::CHAT_BUDGET, fixtures::SEED, fixtures::EMPTY.into());
    let (second, b) =
        fixtures::send_chat(fixtures::CHAT_BUDGET - fixtures::OVER_BOUND, fixtures::SEED, fixtures::EMPTY.into());
    assert_ne!(
        fixtures::encoded(&first.sends.get(&a).expect("first chat").2),
        fixtures::encoded(&second.sends.get(&b).expect("changed chat").2)
    );
}

#[test]
fn close_passes_its_reason_or_empty() {
    for (extra, reason) in
        [(&[][..], b"".as_slice()), (fixtures::CLOSE_REASON, fixtures::CLOSE_REASON_WORDS.as_bytes())]
    {
        let argv = fixtures::extended(fixtures::CLOSE_CALL, extra);
        let (root, call) = fixtures::send_act(argv.as_slice(), fixtures::SEED, fixtures::EMPTY.into());
        let operations = fixtures::close_operations(&root, call);
        assert_eq!(
            operations.as_slice(),
            &[c::Operation::Cancel {
                project: fixtures::PROJECT,
                task: fixtures::TASK,
                reason: fixtures::act_text(reason),
                grace: Some(fixtures::CHAT_SPAN),
            }],
            "{extra:?}"
        );
    }
}
#[test]
fn close_moves_selected_delegates() {
    let mut root = fixtures::chat_root(fixtures::CHAT_BUDGET, fixtures::SEED);
    let argv = fixtures::extended(fixtures::CLOSE_CALL, fixtures::CLOSE_MOVE);
    let call = root.submit(argv.as_slice());
    root.serve(call, fixtures::task_result(fixtures::with_delegates()));
    let operations = fixtures::close_operations(&root, call);
    assert_eq!(
        operations.as_slice(),
        &[
            c::Operation::Move { project: fixtures::PROJECT, task: fixtures::MOVED, reason: fixtures::act_text(b"") },
            c::Operation::Cancel {
                project: fixtures::PROJECT,
                task: fixtures::TASK,
                reason: fixtures::act_text(b""),
                grace: Some(fixtures::CHAT_SPAN)
            },
        ]
    );
}
#[test]
fn proposal_names_preserve_task_or_party() {
    for (argv, proposer) in [
        (fixtures::DECIDE_TASK_CALL, c::Proposer::Task(fixtures::TASK)),
        (fixtures::DECIDE_PARTY_CALL, c::Proposer::Party(fixtures::PARTY)),
    ] {
        let (root, call) = fixtures::send_act(argv, fixtures::SEED, fixtures::EMPTY.into());
        let (_, _, jig_client::Ask::Jig(ask)) = root.sends.get(&call).expect("decision sent") else {
            panic!("jig decision")
        };
        assert_eq!(
            ask.as_ref(),
            &c::Ask::Decide {
                project: fixtures::PROJECT,
                on: c::DecideOn::Proposal {
                    running: None,
                    proposal: c::ProposalKey { proposer, number: fixtures::PROPOSAL },
                    decision: c::Decision::Accepted,
                }
            },
            "{argv:?}"
        );
    }
}
#[test]
fn chat_sends_the_templates_deadline_span() {
    let (root, call) = fixtures::send_chat(fixtures::CHAT_BUDGET, fixtures::SEED, fixtures::EMPTY.into());
    let c::Ask::Create { tasks, .. } = fixtures::act_ask(&root, call) else { panic!("create") };
    assert_eq!(tasks.get(fixtures::EMPTY).expect("one chat").deadline, c::NewDeadline::Span(fixtures::CHAT_SPAN));
}
#[test]
fn client_refusals_exit_1() {
    for outcome in [
        jig_client::Outcome::NotKept,
        jig_client::Outcome::Unknown,
        jig_client::Outcome::Limit,
        jig_client::Outcome::Held,
    ] {
        let (mut root, call) = fixtures::message();
        root.client_answer(call, outcome.clone());
        assert_eq!(root.answer(call).expect("client refused").status, 1, "{outcome:?}");
    }
}
#[test]
fn unconfirmed_says_tools_bug() {
    let (mut root, call) = fixtures::message();
    root.client_answer(call, jig_client::Outcome::Unconfirmed);
    let answer = root.answer(call).expect("unconfirmed answered");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (1, b"tools' bug; unconfirmed request; report it as a finding\n".as_slice())
    );
}
#[test]
fn a_client_key_collision_says_tools_bug_without_sending() {
    let (mut root, _) = fixtures::message();
    crate::root::act_fixture::repeat_number(&mut root.root);
    let call = root.submit(fixtures::OTHER_MESSAGE);
    root.serve(call, fixtures::task_result(fixtures::offered(&[c::ActKind::Message])));
    let answer = root.answer(call).expect("collision answered");
    assert_eq!(
        (answer.status, answer.stderr.as_ref(), root.sent_name(call)),
        (1, b"tools' bug; client key collision; report it as a finding\n".as_slice(), None)
    );
}
#[test]
fn dropped_kept_counts_use_the_selected_format() {
    for (json, expected) in [
        (false, b"dropped: 1 kept records these tools cannot read\n".as_slice()),
        (true, b"{\"dropped\":1}\n".as_slice()),
    ] {
        let mut root = fixtures::started_with(skein_lib::List::with_capacity(fixtures::EMPTY), fixtures::SEED, json);
        root.tell(jig_client::Told::Dropped { count: fixtures::KEPT });
        assert_eq!(root.kept_lines.as_slice(), &[Box::<[u8]>::from(expected)], "json {json}");
    }
}
#[test]
fn a_refusal_exits_2_with_its_alternatives() {
    let json = fixtures::json_message();
    for (argv, refusal, expected) in [
        (fixtures::MESSAGE_CALL, c::Refusal::Moved { now: c::Revision { value: fixtures::HOLD }, what: c::Moved::Spec }, b"task message: The object changed\nread again: task show 41\n".as_slice()),
        (json.as_slice(), c::Refusal::Moved { now: c::Revision { value: fixtures::HOLD }, what: c::Moved::Spec }, b"{\"operation\":\"message\",\"outcome\":{\"refused\":{\"refusal\":{\"moved\":{\"now\":{\"value\":2},\"what\":\"spec\"}},\"at\":null}},\"task\":41,\"to\":null,\"read_again\":\"task show 41\"}".as_slice()),
        (fixtures::MESSAGE_CALL, c::Refusal::Authority { lacking: c::Lacking::Approver, proposable: Some(true) }, b"task message: Authority missing\npropose instead: task message 41 'Use port 8080' --key port-answer\n".as_slice()),
        (json.as_slice(), c::Refusal::Authority { lacking: c::Lacking::Approver, proposable: Some(true) }, b"{\"operation\":\"message\",\"outcome\":{\"refused\":{\"refusal\":{\"authority\":{\"lacking\":\"approver\",\"proposable\":true}},\"at\":null}},\"task\":41,\"to\":null,\"propose_instead\":\"task message 41 'Use port 8080' --key port-answer\"}".as_slice()),
    ] {
        let (mut root, call) = fixtures::send_act(argv, fixtures::SEED, fixtures::EMPTY.into());
        root.answered(call, c::Answer::Refused { refusal, at: None });
        let answer = root.answer(call).expect("refusal answered");
        assert_eq!((answer.status, answer.stderr.as_ref()), (2, expected), "{argv:?}");
    }
}

#[test]
fn dependency_refusals_print_jigs_words_and_integer_facts() {
    for (refusal, words, json) in [
        (
            c::Refusal::Circle { tasks: skein_lib::List::with_capacity(0), cut: true },
            b"These tasks would wait for one another".as_slice(),
            br#""circle":{"tasks":[],"cut":true}"#.as_slice(),
        ),
        (
            c::Refusal::Dependency { dependency: fixtures::TASK, how: c::TaskStatus::Failed },
            b"The added dependency has ended",
            br#""dependency":{"dependency":41,"how":"failed"}"#,
        ),
        (
            c::Refusal::Kept { pending: skein_lib::List::with_capacity(0) },
            b"This answer waits for pending dependencies",
            br#""kept":{"pending":[]}"#,
        ),
    ] {
        for (args, expected) in [
            (fixtures::MESSAGE_CALL, words),
            (&["task", "message", "41", "hello", "--key", "words", "--json"][..], json),
        ] {
            let mut root = fixtures::signed_in(fixtures::PARTY);
            let call = root.submit(args);
            root.serve(call, fixtures::task_result(fixtures::offered(&[c::ActKind::Message])));
            root.answered(call, c::Answer::Refused { refusal: refusal.clone(), at: None });
            let printed = root.answer(call).expect("refused");
            assert!(skein_lib::bytes::find(&printed.stderr, expected).is_some(), "{printed:?}");
        }
    }
}

#[test]
fn sign_in_redirect_refusals_keep_each_reason_in_json() {
    for (why, expected) in [
        (c::SignInRedirectWhy::NotWaiting, br#""sign_in_redirect":{"why":"not_waiting"}"#.as_slice()),
        (c::SignInRedirectWhy::Address, br#""sign_in_redirect":{"why":"address"}"#),
        (c::SignInRedirectWhy::State, br#""sign_in_redirect":{"why":"state"}"#),
        (c::SignInRedirectWhy::TooMany, br#""sign_in_redirect":{"why":"too_many"}"#),
    ] {
        let mut root = fixtures::signed_in(fixtures::PARTY);
        let call = root.submit(&["task", "message", "41", "hello", "--key", "words", "--json"]);
        root.serve(call, fixtures::task_result(fixtures::offered(&[c::ActKind::Message])));
        root.answered(call, c::Answer::Refused { refusal: c::Refusal::SignInRedirect { why }, at: None });
        let printed = root.answer(call).expect("refused");
        assert_eq!(printed.status, 2);
        assert!(skein_lib::bytes::find(&printed.stderr, expected).is_some(), "{printed:?}");
    }
}

#[test]
fn an_account_finishing_outcome_keeps_its_source_in_json() {
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let call = root.submit(&["task", "message", "41", "hello", "--key", "words", "--json"]);
    root.serve(call, fixtures::task_result(fixtures::offered(&[c::ActKind::Message])));
    root.done(call, c::Outcome::Document(c::DocumentOutcome::AccountFinishing { source: 23 }));
    let printed = root.answer(call).expect("answered");
    assert_eq!(printed.status, 0);
    assert!(skein_lib::bytes::find(&printed.stdout, br#""account_finishing":{"source":23}"#).is_some(), "{printed:?}");
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the ordinary test formats the actual request project")]
fn an_owner_proposal_uses_the_returned_role_in_the_original_request_project() {
    let (mut root, call) =
        fixtures::send_chat(fixtures::CHAT_BUDGET + fixtures::OVER_BOUND, fixtures::SEED, fixtures::EMPTY.into());
    let c::Ask::Propose { project, .. } = fixtures::act_ask(&root, call) else { panic!("actual proposal ask") };
    let project = *project;
    root.done(call, c::Outcome::Document(c::DocumentOutcome::Proposed { proposal: fixtures::PROPOSAL, to: 9 }));
    let printed = root.answer(call).expect("actual owner result");
    assert_eq!(printed.status, 0);
    assert_eq!(printed.stdout.as_ref(), format!("proposed: p73/17, to role 9 in project {project}\n").as_bytes());
}

#[test]
#[expect(clippy::disallowed_methods, reason = "ordinary test checks rendered bytes; testing-strategy.md, step tests")]
fn a_restored_owner_proposals_kept_output_retains_its_supplied_facts() {
    for json in [false, true] {
        let mut root = fixtures::started_with(fixtures::restored_chat(), fixtures::SEED, json);
        root.deliver(c::Delivery::Me(Box::new(fixtures::me(fixtures::PARTY))));
        root.done(fixtures::EMPTY, c::Outcome::Document(c::DocumentOutcome::Proposed { proposal: 17, to: 9 }));
        let line = root.kept_lines.get(0).expect("kept line");
        if json {
            assert!(line.windows(b"\"proposal\":17".len()).any(|piece| piece == b"\"proposal\":17"));
            assert!(line.windows(b"\"to\":9".len()).any(|piece| piece == b"\"to\":9"));
        } else {
            assert_eq!(line.as_ref(), b"kept: chat, proposed: p73/17\n");
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "ordinary test checks rendered bytes; testing-strategy.md, step tests")]
fn a_proposal_answer_without_original_request_scope_reports_the_tools_invariant() {
    let (mut root, call) = fixtures::message();
    root.done(call, c::Outcome::Document(c::DocumentOutcome::Proposed { proposal: 17, to: 9 }));
    let printed = root.answer(call).expect("terminal invariant report");
    assert_eq!(printed.status, 1);
    assert!(printed.stdout.is_empty());
    assert!(
        printed
            .stderr
            .windows(b"proposal answer lacks request scope".len())
            .any(|piece| piece == b"proposal answer lacks request scope")
    );
}

#[test]
fn close_rebuilds_the_same_ask_after_the_chat_and_its_delegates_end() {
    let mut task = fixtures::ended_task(c::Phase::Done);
    task.acts = skein_lib::List::with_capacity(fixtures::EMPTY);
    let ending =
        c::Ending::Task(Box::new(c::ChipEnding::Done(c::ResultValue::Report(fixtures::document_text(b"finished")))));
    for extra in [&[][..], fixtures::CLOSE_MOVE] {
        let argv = fixtures::extended(fixtures::CLOSE_CALL, extra);
        let mut first = fixtures::chat_root(fixtures::CHAT_BUDGET, fixtures::SEED);
        let call = first.submit(argv.as_slice());
        first.serve(call, fixtures::task_result(fixtures::with_delegates()));
        let expected = fixtures::act_ask(&first, call).clone();
        let mut replay = fixtures::chat_root(fixtures::CHAT_BUDGET, fixtures::SEED);
        let call = replay.submit(argv.as_slice());
        replay.serve(call, fixtures::ended_task_result(task.clone(), ending.clone()));
        assert_eq!(fixtures::act_ask(&replay, call), &expected);
        assert_eq!(replay.sent_name(call), Some(fixtures::named("close-chat")));
    }
}

#[test]
fn hold_lift_sends_without_a_read_and_prints_done_refused_and_moved() {
    use jig_client::contract as c;
    let argv = &["hold", "lift", "12", "--rev", "1", "--with-tasks", "--key", "lift-12"];
    let cases = [
        (
            c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Lifted { hold: 12, released: 2 })),
            0,
            "done: hold 12 lifted, 2 released\n",
        ),
        (
            c::Answer::Refused {
                refusal: c::Refusal::Authority {
                    lacking: c::Lacking::HoldOwner { hold: 12, owner: c::HoldOwner::Party { person: 3 } },
                    proposable: Some(true),
                },
                at: None,
            },
            2,
            "hold lift: Held by hold 12, placed by person 3: only they, or a role above theirs, may release it\n",
        ),
        (
            c::Answer::Refused {
                refusal: c::Refusal::Moved {
                    what: c::Moved::PlacedHold { revision: c::Revision { value: 2 } },
                    now: c::Revision { value: 2 },
                },
                at: None,
            },
            2,
            "hold lift: The object changed\nrevision now: 2\n",
        ),
    ];
    for (answer, status, expected) in cases {
        let (mut root, call) = fixtures::send_act(argv, fixtures::SEED, 0);
        assert!(!root.reads.contains_key(&call), "a hold lift has no preceding read");
        let jig_client::Ask::Jig(ask) = &root.sends.get(&call).expect("sent directly").2 else { panic!("jig request") };
        assert_eq!(ask.as_ref(), &c::Ask::Lift { hold: 12, revision: c::Revision { value: 1 }, with_tasks: true });
        root.answered(call, answer);
        let printed = root.answer(call).expect("terminal answer");
        assert_eq!(printed.status, status);
        let actual = if status == 0 { &printed.stdout } else { &printed.stderr };
        assert_eq!(actual.as_ref(), expected.as_bytes());
    }
}

#[test]
fn close_names_an_archived_chat_end_only_when_the_authorized_read_proves_it() {
    let ending =
        c::Ending::Task(Box::new(c::ChipEnding::Done(c::ResultValue::Report(fixtures::document_text(b"finished")))));
    for (ended, refusal, names_end) in
        [(true, c::Refusal::Unknown, true), (false, c::Refusal::Unknown, false), (true, c::Refusal::KeyConflict, false)]
    {
        let mut root = fixtures::chat_root(fixtures::CHAT_BUDGET, fixtures::SEED);
        let call = root.submit(fixtures::CLOSE_CALL);
        let page = if ended {
            fixtures::ended_task_result(fixtures::ended_task(c::Phase::Done), ending.clone())
        } else {
            fixtures::task_result(fixtures::with_delegates())
        };
        root.serve(call, page);
        assert_eq!(root.sent_name(call), Some(fixtures::named("close-chat")), "send the keyed ask even after end");
        root.answered(call, c::Answer::Refused { refusal, at: None });
        let answer = root.answer(call).expect("engine refusal answered");
        assert_eq!(answer.status, 2);
        assert_eq!(skein_lib::bytes::find(&answer.stderr, b"chat 41 has ended").is_some(), names_end);
    }
}

#[test]
fn a_cut_question_is_answered_as_any_other() {
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let call = root.submit(&["task", "answer", "41", "3", "Go ahead.", "--key", "long-answer"]);
    let crate::jig::call::Parsed::Call { call: parsed, .. } =
        fixtures::parse(&["task", "answer", "41", "3", "Go ahead."]).expect("answer call")
    else {
        panic!("call")
    };
    let c::ReadResult::Value(c::ReadValue::Question(mut question)) = fixtures::act_document(&parsed) else {
        panic!("question")
    };
    question.words.cut = true;
    root.serve(call, c::ReadResult::Value(c::ReadValue::Question(question)));
    let (_, _, ask) = root.sends.get(&call).expect("answer sent despite cut words");
    assert_eq!(
        ask,
        &jig_client::Ask::Jig(Box::new(c::Ask::Answer {
            project: fixtures::PROJECT,
            on: c::AnswerOn::Question { task: 41, message: 3, words: fixtures::act_text(b"Go ahead.") },
        }))
    );
    root.done(call, c::Outcome::Document(c::DocumentOutcome::Amended { task: 9 }));
    assert_eq!(root.answer(call).expect("answer completed").status, 0);
}

#[test]
fn answering_the_inbox_question_prints_its_kept_identity() {
    let (mut root, call) = fixtures::send_act(
        &["task", "answer", "41", "3", "Go ahead.", "--key", "approval", "--json"],
        fixtures::SEED,
        fixtures::EMPTY.into(),
    );
    root.done(call, c::Outcome::Document(c::DocumentOutcome::QuestionAnswered { task: 41, question: 3, message: 9 }));
    let printed = root.answer(call).expect("answer kept");
    assert_eq!(printed.status, 0);
    assert!(
        skein_lib::bytes::find(&printed.stdout, br#""question_answered":{"task":41,"question":3,"message":9}"#)
            .is_some()
    );
}

// Three retained answers, with a full day's advertised retention.
const HELD_ANSWERS: u32 = 3;
const ROOM_NEXT_DAY: skein_lib::Wall = skein_lib::Wall::from_nanos(86_400_000_000_000);
const FULL_LINE: &[u8] =
    b"temper ctl: the engine holds its 3 answers of the last day; room again at 1970-01-02 00:00 UTC\n";
#[test]
fn answers_full_past_patience_ends_the_call_at_once() {
    let (mut root, call) = fixtures::message();
    root.answers_full(call, HELD_ANSWERS, ROOM_NEXT_DAY);
    let answer = root.answer(call).expect("full answers do not wait for the timeout");
    assert_eq!((answer.status, answer.stderr.as_ref()), (2, FULL_LINE));
    assert!(answer.stdout.is_empty());
    assert_eq!(root.now, skein_lib::Time::ZERO);
}
#[test]
fn answers_full_within_patience_waits_and_then_succeeds() {
    let (mut root, call) = fixtures::message();
    let room_at = skein_lib::Wall::from_nanos(crate::limits::DEADLINE.as_nanos());
    root.answers_full(call, HELD_ANSWERS, room_at);
    assert!(root.answer(call).is_none(), "room at the deadline still permits waiting");
    root.now = skein_lib::Time::from_nanos(1_000_000_000);
    root.wall = skein_lib::Wall::from_nanos(1_000_000_000);
    root.fire();
    root.done(call, c::Outcome::Document(c::DocumentOutcome::Amended { task: 9 }));
    assert_eq!(root.answer(call).expect("retry succeeds").status, 0);
}

#[test]
fn a_call_joining_a_restored_full_request_ends_at_once() {
    let mut root = fixtures::started(fixtures::restored_message(fixtures::PARTY));
    root.deliver(c::Delivery::Me(Box::new(fixtures::me(fixtures::PARTY))));
    root.answers_full(fixtures::EMPTY, HELD_ANSWERS, ROOM_NEXT_DAY);
    let call = root.submit(fixtures::MESSAGE_CALL);
    root.serve(call, fixtures::task_result(fixtures::offered(&[c::ActKind::Message])));
    let answer = root.answer(call).expect("the restored full facts already exceed this call's patience");
    assert_eq!((answer.status, answer.stderr.as_ref()), (2, FULL_LINE));
    assert_eq!(root.root.kept(), fixtures::KEPT, "the original key remains available for another call");
}

#[test]
fn an_owner_refused_release_reaches_the_engine_and_gives_no_propose_advice() {
    use jig_client::contract as c;
    let refusal = c::Refusal::Authority {
        lacking: c::Lacking::HoldOwner { hold: 12, owner: c::HoldOwner::Party { person: 3 } },
        proposable: Some(true),
    };
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let call = root.submit(&["task", "release", "41", "--hold", "1"]);
    let mut task = fixtures::offered(&[c::ActKind::Release]);
    task.acts.get_mut(0).unwrap().admission = c::Admission::Refused(refusal.clone());
    root.serve(call, fixtures::task_result(task));
    assert!(root.sends.contains_key(&call));
    root.answered(call, c::Answer::Refused { refusal, at: None });
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 2);
    assert_eq!(
        answer.stderr.as_ref(),
        b"task release: Held by hold 12, placed by person 3: only they, or a role above theirs, may release it\n"
    );
}

#[test]
fn a_change_cannot_repeat_a_run_of_its_own() {
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let call = root.submit(&["task", "release", "41", "--hold", "1", "--again"]);
    let mut task = fixtures::offered(&[c::ActKind::Release]);
    task.chip.executor = c::ChipExecutor::Procedure { connector: temper_client_protocol_wire::FORGE, kind: 2 };
    root.serve(call, fixtures::task_result(task));
    assert!(!root.sends.contains_key(&call), "no repeat is submitted for authority admission");
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 2);
    assert_eq!(
        answer.stderr.as_ref(),
        b"task release: a change has no run of its own to repeat: release its hold, and it decides afresh\n"
    );
}

#[test]
fn a_plain_change_release_and_an_agents_repeat_still_reach_the_engine() {
    for (executor, again) in [
        (c::ChipExecutor::Procedure { connector: temper_client_protocol_wire::FORGE, kind: 2 }, false),
        (c::ChipExecutor::Agent { charter: 1, scope: None, kind: None }, true),
    ] {
        let mut root = fixtures::signed_in(fixtures::PARTY);
        let words = ["task", "release", "41", "--hold", "1", "--again"];
        let call = root.submit(if again { &words } else { &words[..5] });
        let mut task = fixtures::offered(&[c::ActKind::Release]);
        task.chip.executor = executor;
        root.serve(call, fixtures::task_result(task));
        assert!(root.sends.contains_key(&call));
    }
}

#[test]
fn a_keyed_measure_sends_the_task_project_and_replays_after_lifting_the_hold() {
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let argv = ["task", "measure", "41", "--hold", "9", "--key", "measure-41"];
    let mut task = fixtures::offered(&[]);
    task.project = 7;
    task.chip.executor = c::ChipExecutor::Procedure { connector: temper_client_protocol_wire::FORGE, kind: 2 };
    let held = fixtures::held_task(task.clone(), c::HoldCategory::Procedure);
    for document in [held, task] {
        let call = root.submit(&argv);
        assert_eq!(root.reads.get(&call).unwrap().1, c::Read::Task { task: 41 });
        root.serve(call, fixtures::task_result(document));
        assert_eq!(root.sent_name(call), Some(fixtures::named("measure-41")));
        let jig_client::Ask::Jig(ask) = &root.sends.get(&call).expect("the keyed measure reached jig").2 else {
            panic!("jig request")
        };
        assert_eq!(**ask, c::Ask::Measure { project: 7, task: 41, revision: c::Revision { value: 9 } });
        root.done(call, c::Outcome::Document(c::DocumentOutcome::Released { task: 41 }));
        let printed = root.answer(call).expect("release answer, including the replay");
        assert_eq!((printed.status, printed.stdout.as_ref()), (0, b"done: task 41, release\n".as_slice()));
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the test surrounds each expected recovery with its text or JSON field")]
fn measure_recovers_from_not_offered_using_the_read_hold() {
    let placed_without_revision = fixtures::held_task(fixtures::offered(&[]), c::HoldCategory::Placed { hold: 12 });
    let mut placed = placed_without_revision.clone();
    placed.hold.as_mut().unwrap().placed = Some(c::PlacedHold {
        number: 12,
        owner: c::HoldOwner::Party { person: fixtures::PARTY },
        scope: c::HoldScope::Subtree { task: 41 },
        mode: c::HoldMode::Stop,
        reason: b"parked".as_slice().into(),
        placed_at: fixtures::DECIDED_AT,
        revision: c::Revision { value: 3 },
        lifted: false,
        may_lift: true,
    });
    let uncertain = fixtures::held_task(fixtures::offered(&[]), c::HoldCategory::Uncertain { entry: 13 });
    let agent = fixtures::held_task(fixtures::offered(&[]), c::HoldCategory::Stopped);
    for (task, next) in [
        (placed, "hold lift 12 --rev 3 --with-tasks"),
        (placed_without_revision, "read the revision of placed hold 12 with task show 41, then use hold lift"),
        (
            uncertain,
            "task release 41 --hold 9 (add --again only if the effect did not happen and you want to repeat it)",
        ),
        (agent, "task release 41 --hold 9"),
    ] {
        for json in [false, true] {
            let mut root = fixtures::signed_in(fixtures::PARTY);
            let words = ["task", "measure", "41", "--hold", "2", "--json"];
            let call = root.submit(if json { &words } else { &words[..5] });
            root.serve(call, fixtures::task_result(task.clone()));
            assert!(root.sent_name(call).is_some(), "the task read cannot refuse a replay");
            root.answered(call, c::Answer::Refused { refusal: c::Refusal::NotOffered, at: None });
            let printed = root.answer(call).unwrap();
            assert_eq!(printed.status, 2);
            let expected = if json { format!("\"next\":\"{next}\"") } else { format!("\nuse instead: {next}\n") };
            let bytes = printed.stderr;
            assert!(skein_lib::bytes::find(&bytes, expected.as_bytes()).is_some(), "missing {expected}");
        }
    }
}

#[test]
fn measure_keeps_the_engines_moved_revision_and_authority_refusal() {
    for (refusal, expected) in [
        (
            c::Refusal::Moved { now: c::Revision { value: 7 }, what: c::Moved::Hold { reason: None } },
            "task measure: The object changed\nrevision now: 7\nread again: task show 41\n",
        ),
        (
            c::Refusal::Authority {
                lacking: c::Lacking::HoldOwner { hold: 12, owner: c::HoldOwner::Party { person: 3 } },
                proposable: Some(true),
            },
            "task measure: Held by hold 12, placed by person 3: only they, or a role above theirs, may release it\n",
        ),
    ] {
        let mut root = fixtures::signed_in(fixtures::PARTY);
        let call = root.submit(&["task", "measure", "41", "--hold", "2"]);
        let task = fixtures::held_task(fixtures::offered(&[]), c::HoldCategory::Uncertain { entry: 13 });
        root.serve(call, fixtures::task_result(task));
        root.answered(call, c::Answer::Refused { refusal, at: None });
        let printed = root.answer(call).unwrap();
        assert_eq!((printed.status, printed.stderr.as_ref()), (2, expected.as_bytes()));
    }
}

fn answer_contract() -> c::TaskContractDocument {
    let mut choices = skein_lib::List::with_capacity(1);
    choices
        .push(c::VerdictChoice { code: 1, words: 4, followups: 0, fields: skein_lib::List::with_capacity(0) })
        .expect("one choice");
    c::TaskContractDocument::Verdict { choices, cut: false }
}
fn contract_refusal() -> c::Refusal {
    c::Refusal::Limit { which: c::Limit::Admission { which: c::AdmissionLimit::Contract } }
}
fn refused_answer(
    contract: c::TaskContractDocument,
    form: &[&str],
    refusal: c::Refusal,
    json: bool,
) -> crate::jig::Printed {
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let mut args = skein_lib::List::with_capacity(10);
    for arg in ["task", "answer", "41", "--rev", "7"] {
        args.push(arg).expect("answer arguments");
    }
    for arg in form {
        args.push(*arg).expect("answer form");
    }
    if json {
        args.push("--json").expect("JSON flag");
    }
    let call = root.submit(args.as_slice());
    let mut document = fixtures::person_document();
    document.contract = contract;
    root.serve(call, c::ReadResult::Value(c::ReadValue::PersonTask(Box::new(document))));
    assert!(root.sends.contains_key(&call), "the engine decides whether the answer fits its contract");
    root.answered(call, c::Answer::Refused { refusal, at: None });
    root.answer(call).expect("engine refused")
}
#[test]
fn a_person_answer_past_its_contract_names_the_bound() {
    for (contract, form, expected) in [
        (
            answer_contract(),
            &["1", "blue!"][..],
            b"task answer: Limit reached: task 41's reason for choice 1 is at most 4 bytes\n".as_slice(),
        ),
        (
            c::TaskContractDocument::Report { words: 4 },
            &["words"][..],
            b"task answer: Limit reached: task 41's words are at most 4 bytes\n".as_slice(),
        ),
        (
            answer_contract(),
            &["1", "éé!"][..],
            b"task answer: Limit reached: task 41's reason for choice 1 is at most 4 bytes\n".as_slice(),
        ),
    ] {
        for json in [false, true] {
            let printed = refused_answer(contract.clone(), form, contract_refusal(), json);
            assert_eq!(printed.status, 2);
            if json {
                assert!(skein_lib::bytes::find(&printed.stderr, br#""bound":4"#).is_some(), "{printed:?}");
            } else {
                assert_eq!(printed.stderr.as_ref(), expected);
            }
        }
    }
}
#[test]
fn a_choice_for_words_names_the_contract_and_answer_instead() {
    for reason in ["blue", "blue!"] {
        for json in [false, true] {
            let printed =
                refused_answer(c::TaskContractDocument::Report { words: 4 }, &["1", reason], contract_refusal(), json);
            assert_eq!(printed.status, 2);
            if json {
                for field in [
                    br#""takes":"words""#.as_slice(),
                    br#""bound":4"#,
                    br#""answer_instead":"task answer 41 --rev 7 TEXT""#,
                ] {
                    assert!(skein_lib::bytes::find(&printed.stderr, field).is_some(), "{printed:?}");
                }
                assert!(skein_lib::bytes::find(&printed.stderr, br#""choices""#).is_none());
            } else {
                assert_eq!(printed.stderr.as_ref(), b"task answer: Limit reached: task 41 takes words, at most 4 bytes, not a choice\nanswer instead: task answer 41 --rev 7 TEXT\n");
            }
        }
    }
}
#[test]
fn a_choice_for_approval_names_the_contract_and_answer_instead() {
    for reason in ["blue", "blue!"] {
        for json in [false, true] {
            let contract = c::TaskContractDocument::Approval {
                state: Box::new([]),
                part: c::Part { connector: 1, kind: c::PartKind::Resource, key: c::PartKey::Number(0) },
            };
            let printed = refused_answer(contract, &["1", reason], contract_refusal(), json);
            assert_eq!(printed.status, 2);
            if json {
                for field in [
                    br#""takes":"approval""#.as_slice(),
                    br#""answer_instead":"task answer 41 --rev 7 --approve STATE [TEXT]""#,
                ] {
                    assert!(skein_lib::bytes::find(&printed.stderr, field).is_some(), "{printed:?}");
                }
                assert!(skein_lib::bytes::find(&printed.stderr, br#""bound""#).is_none());
                assert!(skein_lib::bytes::find(&printed.stderr, br#""choices""#).is_none());
            } else {
                assert_eq!(printed.stderr.as_ref(), b"task answer: Limit reached: task 41 takes an approval, not a choice\nanswer instead: task answer 41 --rev 7 --approve STATE [TEXT]\n");
            }
        }
    }
}
#[test]
fn a_missing_choice_names_the_whole_contracts_codes_in_read_order() {
    for (codes, text, field) in [
        (
            [1, 3],
            b"task answer: Limit reached: task 41 has no choice 2; its choices are 1, 3\n".as_slice(),
            br#""choices":[1,3]"#.as_slice(),
        ),
        (
            [3, 1],
            b"task answer: Limit reached: task 41 has no choice 2; its choices are 3, 1\n".as_slice(),
            br#""choices":[3,1]"#.as_slice(),
        ),
    ] {
        for reason in ["blue", "blue!"] {
            for json in [false, true] {
                let mut choices = skein_lib::List::with_capacity(2);
                for code in codes {
                    choices
                        .push(c::VerdictChoice {
                            code,
                            words: 4,
                            followups: 0,
                            fields: skein_lib::List::with_capacity(0),
                        })
                        .expect("two choices");
                }
                let printed = refused_answer(
                    c::TaskContractDocument::Verdict { choices, cut: false },
                    &["2", reason],
                    contract_refusal(),
                    json,
                );
                assert_eq!(printed.status, 2);
                if json {
                    assert!(skein_lib::bytes::find(&printed.stderr, field).is_some(), "{printed:?}");
                    for absent in [br#""bound""#.as_slice(), br#""takes""#, br#""answer_instead""#] {
                        assert!(skein_lib::bytes::find(&printed.stderr, absent).is_none());
                    }
                } else {
                    assert_eq!(printed.stderr.as_ref(), text);
                }
            }
        }
    }
}
#[test]
fn a_refusal_with_no_bound_the_task_asks_for_stays_bare() {
    let mut cut_contract = answer_contract();
    if let c::TaskContractDocument::Verdict { choices, cut } = &mut cut_contract {
        assert!(!choices.is_empty());
        *cut = true;
    }
    for (contract, form, refusal) in [
        (answer_contract(), &["1", "blue"][..], contract_refusal()),
        (c::TaskContractDocument::Report { words: 4 }, &["blue"][..], contract_refusal()),
        (cut_contract, &["2", "blue!"][..], contract_refusal()),
        (
            c::TaskContractDocument::Verdict { choices: skein_lib::List::with_capacity(0), cut: false },
            &["2", "blue!"][..],
            contract_refusal(),
        ),
        (c::TaskContractDocument::Job { bytes: 4 }, &["1", "blue!"][..], contract_refusal()),
        (c::TaskContractDocument::Change { connector: 1, kind: 2, words: 4 }, &["1", "blue!"][..], contract_refusal()),
        (answer_contract(), &["--approve", "", "blue!"][..], contract_refusal()),
        (answer_contract(), &["words"][..], contract_refusal()),
        (answer_contract(), &["--cannot", "blue!"][..], contract_refusal()),
        (
            c::TaskContractDocument::Approval {
                state: Box::new([]),
                part: c::Part { connector: 1, kind: c::PartKind::Resource, key: c::PartKey::Number(0) },
            },
            &["--approve", "", "blue!"][..],
            contract_refusal(),
        ),
        (answer_contract(), &["1", "blue!"][..], c::Refusal::Limit { which: c::Limit::Inbox { task: 41, limit: 4 } }),
        (
            c::TaskContractDocument::Report { words: 4 },
            &["1", "blue!"][..],
            c::Refusal::Limit { which: c::Limit::Inbox { task: 41, limit: 4 } },
        ),
        (answer_contract(), &["2", "blue!"][..], c::Refusal::Limit { which: c::Limit::Inbox { task: 41, limit: 4 } }),
    ] {
        for json in [false, true] {
            let printed = refused_answer(contract.clone(), form, refusal.clone(), json);
            assert_eq!(printed.status, 2);
            if json {
                for absent in [br#""bound""#.as_slice(), br#""takes""#, br#""choices""#, br#""answer_instead""#] {
                    assert!(skein_lib::bytes::find(&printed.stderr, absent).is_none(), "{printed:?}");
                }
            } else {
                assert_eq!(printed.stderr.as_ref(), b"task answer: Limit reached\n");
            }
        }
    }
    for json in [false, true] {
        let mut records = fixtures::restored_message(fixtures::PARTY);
        records.get_mut(0).expect("restored answer").request.request = jig_client::Ask::Jig(Box::new(c::Ask::Answer {
            project: fixtures::PROJECT,
            on: c::AnswerOn::Person {
                task: 41,
                revision: c::Revision { value: 7 },
                answer: c::PersonAnswer::Words(fixtures::act_text(b"words")),
            },
        }));
        let mut root = fixtures::started_with(records, fixtures::SEED, json);
        root.deliver(c::Delivery::Me(Box::new(fixtures::me(fixtures::PARTY))));
        root.answered(fixtures::EMPTY, c::Answer::Refused { refusal: contract_refusal(), at: None });
        let line = root.kept_lines.as_slice().first().expect("restored refusal");
        if json {
            assert!(skein_lib::bytes::find(line, br#""bound""#).is_none());
        } else {
            assert_eq!(line.as_ref(), b"kept: answer, answer: Limit reached\n");
        }
    }
}
