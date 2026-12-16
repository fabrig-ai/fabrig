use crate::tests::fixtures as f;
use jig_client::contract as c;
use skein_lib::List;

#[test]
fn amend_sends_only_the_main_choice_change() {
    let (root, call) = f::send_choice_amend(f::MODEL_AMEND, f::choice_task(c::Admission::Allowed));
    assert_eq!(
        f::act_ask(&root, call),
        &c::Ask::Amend {
            project: f::PROJECT,
            task: f::TASK,
            revision: Some(c::Revision { value: f::CHOICE_SPEC }),
            change: f::model_change(Some(f::EFFORT_NAME)),
            reason: f::act_text(b"because"),
        }
    );
}
#[test]
fn amend_sends_the_named_effort() {
    let (root, call) = f::send_choice_amend(f::MODEL_AMEND, f::choice_task(c::Admission::Allowed));
    let c::Ask::Amend { change, .. } = f::act_ask(&root, call) else { panic!("amend") };
    assert_eq!(change.llm.as_ref().expect("choice").main.as_ref().unwrap().effort, Some(f::act_text(f::EFFORT_NAME)));
}
const AMEND: &[&str] = &["task", "amend", "41", "--rev", "7", "because"];

#[test]
fn amend_sends_speeds_in_a_main_replacement_or_a_subagent_edit() {
    for (flags, main) in [
        (&["--model", "chosen-model", "--speed", "fast", "--key", "main-speed"][..], true),
        (&["--sub-agent-speed", "plain-model:fast"][..], false),
    ] {
        let mut me = f::choice_me(f::CHAT_BUDGET);
        let models = &mut me.projects.get_mut(0).unwrap().models;
        for index in 0..models.len() {
            models.get_mut(index).unwrap().speeds = List::from_boxed(Box::new([f::speed_offer(b"fast")]));
        }
        let mut task = f::choice_task(c::Admission::Allowed);
        let choice = task.llm.as_mut().unwrap();
        choice.main.as_mut().unwrap().speed = Some(f::act_text(b"standard"));
        let mut plain = f::model_effort(b"plain-model", None);
        plain.speed = Some(f::act_text(b"standard"));
        let mut other = choice.subagents.as_ref().unwrap().get(0).unwrap().clone();
        other.speed = Some(f::act_text(b"ultrafast"));
        choice.subagents = Some(List::from_boxed(Box::new([plain, other])));
        let mut expected = choice.clone();
        if main {
            expected.main = Some(f::model_effort(f::MODEL_NAME, Some(f::EFFORT_NAME)));
            expected.main.as_mut().unwrap().speed = Some(f::act_text(b"fast"));
        } else {
            expected.subagents.as_mut().unwrap().get_mut(0).unwrap().speed = Some(f::act_text(b"fast"));
        }

        let argv = f::extended(AMEND, flags);
        let call = f::call(argv.as_slice());
        let json = crate::jig::json::write_call(crate::table::TOOLS, &call).unwrap();
        let decoded = f::from_json(&json);
        assert_eq!(decoded, call);
        for call in [call, decoded] {
            let mut root = f::choice_root(me.clone());
            let sent = root.submit_prepared(call, false, None);
            root.serve(sent, f::task_result(task.clone()));
            let c::Ask::Amend { change, revision, .. } = f::act_ask(&root, sent) else { panic!("amend") };
            assert_eq!(*revision, Some(c::Revision { value: f::CHOICE_SPEC }));
            assert_eq!(change.llm.as_ref(), Some(&expected));
        }
    }
}

#[test]
fn amend_refuses_speed_for_a_model_the_task_does_not_keep() {
    let argv = f::extended(AMEND, &["--sub-agent-speed", "plain-model:standard"]);
    let (mut root, call) = f::send_choice_amend(argv.as_slice(), f::choice_task(c::Admission::Allowed));
    assert!(root.sends.is_empty());
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 1);
    assert_eq!(
        answer.stderr.as_ref(),
        b"--sub-agent-speed plain-model:standard: plain-model is not one of the task's sub-agents\n"
    );
}

#[test]
fn amend_can_start_a_task_choice() {
    let mut task = f::choice_task(c::Admission::Allowed);
    task.llm = None;
    // A previously claimed account is a separate fact, never copied into the preference.
    task.kept_account = Some(99);
    let (root, call) = f::send_choice_amend(f::MODEL_AMEND, task);
    let c::Ask::Amend { change, .. } = f::act_ask(&root, call) else { panic!("amend") };
    assert_eq!(
        change.llm,
        Some(c::LlmChoice {
            later: None,
            account: None,
            main: Some(f::model_effort(f::MODEL_NAME, Some(f::EFFORT_NAME))),
            subagents: Some(List::with_capacity(0)),
        })
    );
}
#[test]
fn amend_proposes_the_exact_change() {
    let (root, call) = f::send_choice_amend(
        f::MODEL_AMEND,
        f::choice_task(c::Admission::Proposed { to: c::Recipient::Party(f::RECIPIENT) }),
    );
    assert_eq!(
        f::act_ask(&root, call),
        &c::Ask::Propose {
            project: f::PROJECT,
            action: c::ProposeAction::Amendment {
                task: f::TASK,
                revision: c::Revision { value: f::CHOICE_SPEC },
                change: f::model_change(Some(f::EFFORT_NAME)),
            },
            reason: f::act_text(b"because"),
        }
    );
}
#[test]
fn amend_sends_within_a_bounded_offer() {
    let mut task = f::choice_task(c::Admission::Allowed);
    task.acts.get_mut(0).expect("amend offer").admission = c::Admission::Bounded {
        within: c::Bounds::Amend {
            budget_left: 0,
            grants: List::with_capacity(0),
            implications: List::with_capacity(0),
            authority: Box::new(task.authority.clone()),
            ceiling: Box::new(task.authority.clone()),
        },
        beyond: c::Beyond::Refused(c::Refusal::NotOffered),
    };
    let (root, call) = f::send_choice_amend(f::MODEL_AMEND, task);
    assert_eq!(
        f::act_ask(&root, call),
        &c::Ask::Amend {
            project: f::PROJECT,
            task: f::TASK,
            revision: Some(c::Revision { value: f::CHOICE_SPEC }),
            change: f::model_change(Some(f::EFFORT_NAME)),
            reason: f::act_text(b"because"),
        }
    );
}
#[test]
fn a_named_amend_reaches_the_engine_even_when_the_offer_is_denied() {
    let (mut root, call) =
        f::send_choice_amend(f::MODEL_AMEND, f::choice_task(c::Admission::Refused(c::Refusal::NotOffered)));
    assert!(root.sent_name(call).is_some());
    root.answered(call, c::Answer::Refused { refusal: c::Refusal::NotOffered, at: None });
    assert_eq!(root.answer(call).expect("engine refused").status, 2);
}
#[test]
fn a_named_amend_without_an_offer_still_reaches_the_engine() {
    let mut task = f::choice_task(c::Admission::Allowed);
    task.acts.clear();
    let (mut root, call) = f::send_choice_amend(f::MODEL_AMEND, task);
    assert!(root.sent_name(call).is_some());
    root.answered(call, c::Answer::Refused { refusal: c::Refusal::NotOffered, at: None });
    assert_eq!(root.answer(call).expect("engine refused").status, 2);
}
#[test]
fn amend_requires_a_change() {
    assert_eq!(
        f::parse(&["task", "amend", "41", "--rev", "7", "because"]),
        Err(crate::jig::argv::Usage::Missing { tool: 31, form: 0, argument: 2 })
    );
}
#[test]
fn amend_requires_a_revision_for_a_model_change() {
    for flag in [["--model", "chosen-model"], ["--sub-agent-speed", "plain-model:fast"]] {
        let argv = f::extended(&["task", "amend", "41", "because"], &flag);
        assert_eq!(f::parse(argv.as_slice()), Err(crate::jig::argv::Usage::AmendmentRevision));
    }
}
#[test]
fn amend_requires_a_reason() {
    assert_eq!(
        f::parse(&["task", "amend", "41", "--rev", "7", "--model", "chosen-model"]),
        Err(crate::jig::argv::Usage::Missing { tool: 31, form: 0, argument: 12 })
    );
}
#[test]
fn amend_refuses_an_unknown_model() {
    let (mut root, call) = f::send_choice_amend(
        &["task", "amend", "41", "--rev", "7", "--model", "unknown", "because"],
        f::choice_task(c::Admission::Allowed),
    );
    assert!(root.sends.is_empty());
    let answer = root.answer(call).expect("unknown model");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (1, b"--model unknown: not among the models you may choose in this project\n".as_slice())
    );
}
#[test]
fn amend_refuses_an_unknown_effort() {
    let (mut root, call) = f::send_choice_amend(
        &["task", "amend", "41", "--rev", "7", "--model", "chosen-model", "--effort", "unknown", "because"],
        f::choice_task(c::Admission::Allowed),
    );
    assert!(root.sends.is_empty());
    let answer = root.answer(call).expect("unknown effort");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (1, b"--effort unknown: not an effort chosen-model declares; it declares high\n".as_slice())
    );
}
#[test]
fn amend_refuses_an_account_flag() {
    assert_eq!(
        f::parse(f::extended(f::MODEL_AMEND, &["--account", "43"]).as_slice()),
        Err(crate::jig::argv::Usage::Unknown { at: 10 })
    );
}
#[test]
fn amend_choice_roundtrips_through_json() {
    let call = f::call(f::MODEL_AMEND);
    let json = crate::jig::json::write_call(crate::table::TOOLS, &call).expect("call JSON");
    assert_eq!(f::from_json(&json), call);
}
#[test]
fn amend_choice_roundtrips_through_printing() {
    let call = f::call(f::EFFORTLESS_AMEND);
    assert_eq!(f::printed(&call), crate::jig::call::Parsed::Call { call, json: false });
}
#[test]
fn a_named_amend_sends_the_callers_key() {
    let (root, call) = f::send_choice_amend(f::MODEL_AMEND, f::choice_task(c::Admission::Allowed));
    assert_eq!(root.sent_name(call), Some(f::named("model-amend")));
}
#[test]
fn an_unnamed_amend_draws_a_key() {
    let (root, call) = f::send_choice_amend(
        &["task", "amend", "41", "--rev", "7", "--model", "chosen-model", "--effort", "high", "because"],
        f::choice_task(c::Admission::Allowed),
    );
    assert_eq!(root.sent_name(call), Some(*root.saved.get(&call).expect("drawn key saved")));
}
#[test]
fn amend_prints_done() {
    let (mut root, call) = f::send_choice_amend(f::MODEL_AMEND, f::choice_task(c::Admission::Allowed));
    root.done(call, c::Outcome::Document(c::DocumentOutcome::Amended { task: 9 }));
    let answer = root.answer(call).expect("done");
    assert_eq!((answer.status, answer.stdout.as_ref()), (0, b"done: task 41, amend\n".as_slice()));
}
#[test]
fn amend_prints_the_role_file_refusal_after_its_name() {
    const ROLE_TASK: u64 = 4210;
    const WORDS: &[u8] = b"task 4210 is the role .temper/roles/triager.toml: change the file";
    let mut argv: Box<[_]> = f::MODEL_AMEND.into();
    *argv.get_mut(2).expect("the task argument after task amend") = "4210";
    let mut task = f::choice_task(c::Admission::Allowed);
    task.chip.task = ROLE_TASK;
    let (mut root, call) = f::send_choice_amend(&argv, task);
    root.answered(call, c::Answer::Refused { refusal: c::Refusal::Recipe { words: WORDS.into() }, at: None });
    let answer = root.answer(call).expect("refusal");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (2, b"task amend: task 4210 is the role .temper/roles/triager.toml: change the file\n".as_slice()),
    );
}

#[test]
fn amend_renders_an_engine_llm_refusal() {
    let (mut root, call) = f::send_choice_amend(f::MODEL_AMEND, f::choice_task(c::Admission::Allowed));
    root.answered(
        call,
        c::Answer::Refused {
            refusal: c::Refusal::Llm { model: f::act_text(f::MODEL_NAME), why: c::LlmWhy::Authority },
            at: None,
        },
    );
    let answer = root.answer(call).expect("refusal");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (2, b"task amend: This model cannot be chosen: chosen-model\n".as_slice())
    );
}
#[test]
fn amend_renders_a_json_llm_refusal() {
    let argv = f::extended(f::MODEL_AMEND, f::JSON_FLAG);
    let (mut root, call) = f::send_choice_amend(argv.as_slice(), f::choice_task(c::Admission::Allowed));
    root.answered(
        call,
        c::Answer::Refused {
            refusal: c::Refusal::Llm { model: f::act_text(f::MODEL_NAME), why: c::LlmWhy::Effort },
            at: None,
        },
    );
    let answer = root.answer(call).expect("refusal");
    assert_eq!((answer.status, answer.stderr.as_ref()),
        (2, br#"{"operation":"amend","outcome":{"refused":{"refusal":{"llm":{"model":"chosen-model","why":"effort"}},"at":null}},"task":41,"to":null}"#.as_slice()));
}
#[test]
fn amend_renders_an_engine_account_refusal() {
    let (mut root, call) = f::send_choice_amend(f::MODEL_AMEND, f::choice_task(c::Admission::Allowed));
    root.answered(
        call,
        c::Answer::Refused { refusal: c::Refusal::Account { account: 43, why: c::AccountWhy::Limited }, at: None },
    );
    let answer = root.answer(call).expect("refusal");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (2, b"task amend: Kept account is limited; cannot switch to account 43\n".as_slice())
    );
}
#[test]
fn amend_renders_a_moved_spec_refusal() {
    let (mut root, call) = f::send_choice_amend(f::MODEL_AMEND, f::choice_task(c::Admission::Allowed));
    root.answered(
        call,
        c::Answer::Refused {
            refusal: c::Refusal::Moved { now: c::Revision { value: f::CHOICE_SPEC + 1 }, what: c::Moved::Spec },
            at: None,
        },
    );
    let answer = root.answer(call).expect("refusal");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (2, b"task amend: The object changed\nread again: task show 41\n".as_slice())
    );
}
#[test]
fn task_offers_print_the_general_amend_form() {
    let (mut root, call, _) = f::task_read();
    let mut task = f::choice_task(c::Admission::Allowed);
    task.spec_revision = c::Revision { value: 8 };
    root.serve(call, f::task_result(task));
    let answer = root.answer(call).expect("task read");
    assert!(skein_lib::bytes::find(&answer.stdout, b"task amend 41 --rev 8 CHANGE... REASON --key KEY").is_some());
}

#[test]
fn a_bounded_amend_prints_its_call_alone() {
    for beyond in
        [c::Beyond::Proposed { to: c::Recipient::Party(f::PARTY) }, c::Beyond::Refused(c::Refusal::NotOffered)]
    {
        let mut task = f::choice_task(f::bounded_offer(beyond));
        task.spec_revision = c::Revision { value: 8 };
        let answer = f::read_answer(f::TASK_CALL, f::task_result(task));
        assert_eq!(answer.status, 0);
        assert!(
            skein_lib::bytes::find(&answer.stdout, b"\n  task amend 41 --rev 8 CHANGE... REASON --key KEY\n").is_some()
        );
        assert!(skein_lib::bytes::find(&answer.stdout, b"authority {").is_none());
    }
}
#[test]
fn a_bounded_amends_json_keeps_its_bounds() {
    for beyond in
        [c::Beyond::Proposed { to: c::Recipient::Party(f::PARTY) }, c::Beyond::Refused(c::Refusal::NotOffered)]
    {
        let mut task = f::choice_task(f::bounded_offer(beyond));
        task.spec_revision = c::Revision { value: 8 };
        let answer = f::read_answer(f::TASK_JSON_CALL, f::task_result(task));
        assert_eq!(answer.status, 0);
        for field in [b"\"bounded\"".as_slice(), b"\"within\"", b"\"beyond\""] {
            assert!(skein_lib::bytes::find(&answer.stdout, field).is_some(), "missing {field:?}");
        }
    }
}
#[test]
fn amend_refusal_keeps_the_named_retry() {
    let (mut root, call) = f::send_choice_amend(f::MODEL_AMEND, f::choice_task(c::Admission::Allowed));
    root.answered(
        call,
        c::Answer::Refused {
            refusal: c::Refusal::Authority { lacking: c::Lacking::Approver, proposable: Some(true) },
            at: None,
        },
    );
    assert_eq!(root.answer(call).expect("refusal").stderr.as_ref(),
        b"task amend: Authority missing\npropose instead: task amend 41 because --rev 7 --model chosen-model --effort high --key model-amend\n");
}
#[test]
fn a_named_amend_is_stable_across_clocks() {
    let (first, a) = f::send_choice_amend(f::MODEL_AMEND, f::choice_task(c::Admission::Allowed));
    let mut second = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    second.now = skein_lib::Time::from_nanos(f::LATER);
    second.wall = skein_lib::Wall::from_nanos(f::LATER);
    let b = second.submit(f::MODEL_AMEND);
    second.serve(b, f::task_result(f::choice_task(c::Admission::Allowed)));
    assert_eq!(
        f::encoded(&first.sends.get(&a).expect("first ask").2),
        f::encoded(&second.sends.get(&b).expect("second ask").2)
    );
}

#[test]
fn amend_sends_no_effort_for_an_effortless_model() {
    let (root, call) = f::send_choice_amend(f::EFFORTLESS_AMEND, f::choice_task(c::Admission::Allowed));
    let c::Ask::Amend { change, .. } = f::act_ask(&root, call) else { panic!("amend") };
    let mut expected = f::prior_choice();
    expected.main = Some(f::model_effort(f::EFFORTLESS_MODEL_NAME, None));
    assert_eq!(change.llm, Some(expected));
}
#[test]
fn task_without_llm_offers_the_general_amend_form() {
    let (mut root, call, _) = f::task_read();
    let mut task = f::choice_task(c::Admission::Allowed);
    task.spec_revision = c::Revision { value: 8 };
    task.llm = None;
    root.serve(call, f::task_result(task));
    let answer = root.answer(call).expect("task read");
    assert!(skein_lib::bytes::find(&answer.stdout, b"task amend 41 --rev 8 CHANGE... REASON --key KEY").is_some());
}
