use crate::tests::fixtures as f;
use jig_client::contract as c;
use skein_lib::List;

#[test]
fn task_show_prints_main_and_subagent_choices() {
    let mut choice = f::prior_choice();
    choice.main = f::model_effort(b"gpt-6.2-sol", Some(b"high"));
    choice.main.speed = Some(f::act_text(b"ultrafast"));
    let text = task_choice_text(Some(choice.clone()));
    assert!(
        skein_lib::bytes::find(
            &text,
            b"\nmain model: gpt-6.2-sol/high at ultrafast\nsub-agent model: small-model/low\n"
        )
        .is_some()
    );
    assert!(skein_lib::bytes::find(&text, b"account:").is_none());

    let (mut root, call) = f::read_call(f::TASK_JSON_CALL);
    let mut task = f::waiting_goal();
    task.llm = Some(choice);
    root.serve(call, f::task_result(task));
    let answer = root.answer(call).expect("task JSON");
    assert_eq!(answer.status, 0);
    let task: serde_json::Value = serde_json::from_slice(&answer.stdout).unwrap();
    assert_eq!(task["llm"]["main"]["speed"], "ultrafast");
    assert_eq!(task["llm"]["subagents"][0].get("speed"), Some(&serde_json::Value::Null));
}

#[test]
fn task_show_without_choice_keeps_its_panel() {
    let text = task_choice_text(None);
    f::check_golden("task_goal_waiting", &text);
}

#[test]
fn task_show_keeps_subagent_order_and_optional_efforts() {
    let mut choice = f::prior_choice();
    choice.main.effort = None;
    let mut subagents = List::with_capacity(2);
    subagents.push(choice.subagents.get(0).expect("first sub-agent").clone()).expect("first choice");
    subagents.push(f::model_effort(b"plain-model", None)).expect("second choice");
    choice.subagents = subagents;
    let text = task_choice_text(Some(choice));
    assert!(
        skein_lib::bytes::find(
            &text,
            b"\nmain model: template-model\nsub-agent model: small-model/low\nsub-agent model: plain-model\n"
        )
        .is_some()
    );
}

fn task_choice_text(choice: Option<c::LlmChoice>) -> Box<[u8]> {
    let (mut root, call, mut task) = f::task_read();
    task.llm = choice;
    root.serve(call, f::task_result(task));
    let answer = root.answer(call).expect("task panel");
    assert_eq!(answer.status, 0);
    answer.stdout
}

#[test]
fn chat_uses_the_named_model() {
    let mut me = f::choice_me(f::CHAT_BUDGET);
    me.projects.get_mut(0).unwrap().templates.get_mut(0).unwrap().llm.as_mut().unwrap().main.speed =
        Some(f::act_text(b"fast"));
    let mut root = f::choice_root(me);
    let call = root.submit(f::MODEL_CHAT);
    let main = &f::chat_task(&root, call).llm.as_ref().expect("choice").main;
    assert_eq!(main.model.bytes(), f::MODEL_NAME);
    assert_eq!(main.speed, None);
}
#[test]
fn chat_uses_the_named_effort() {
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let call = root.submit(f::MODEL_CHAT);
    assert_eq!(f::chat_task(&root, call).llm.as_ref().expect("choice").main.effort, Some(f::act_text(f::EFFORT_NAME)));
}
#[test]
fn chat_keeps_the_template_account() {
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let call = root.submit(f::MODEL_CHAT);
    assert_eq!(f::chat_task(&root, call).llm.as_ref().expect("choice").account, f::prior_choice().account);
}
#[test]
fn chat_keeps_the_template_subagents() {
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let call = root.submit(f::MODEL_CHAT);
    assert_eq!(f::chat_task(&root, call).llm.as_ref().expect("choice").subagents, f::prior_choice().subagents);
}
#[test]
fn chat_keeps_the_template_choice() {
    let mut me = f::choice_me(f::CHAT_BUDGET);
    me.projects.get_mut(0).unwrap().templates.get_mut(0).unwrap().llm.as_mut().unwrap().main.speed =
        Some(f::act_text(b"fast"));
    let expected = jig_client::shapes::chat(&me, f::PROJECT, f::call_words(f::CREATE_CHAT_CALL, 2)).expect("shape");
    let mut root = f::choice_root(me);
    let call = root.submit(f::CREATE_CHAT_CALL);
    assert_eq!(f::act_ask(&root, call), &expected);
}
#[test]
fn chat_keeps_the_engine_default() {
    let me = f::chat_me(f::CHAT_BUDGET);
    let expected = jig_client::shapes::chat(&me, f::PROJECT, f::call_words(f::CREATE_CHAT_CALL, 2)).expect("shape");
    let mut root = f::choice_root(me);
    let call = root.submit(f::CREATE_CHAT_CALL);
    assert_eq!(f::act_ask(&root, call), &expected);
}
#[test]
fn chat_can_name_a_model_without_a_template_choice() {
    let mut me = f::choice_me(f::CHAT_BUDGET);
    me.projects.get_mut(0).expect("project").templates.get_mut(0).expect("template").llm = None;
    let mut root = f::choice_root(me);
    let call = root.submit(f::MODEL_CHAT);
    assert_eq!(
        f::chat_task(&root, call).llm,
        Some(c::LlmChoice {
            later: None,
            account: None,
            main: f::model_effort(f::MODEL_NAME, Some(f::EFFORT_NAME)),
            subagents: List::with_capacity(0),
        })
    );
}
#[test]
fn chat_proposes_the_named_choice() {
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET + f::OVER_BOUND));
    let call = root.submit(f::MODEL_CHAT);
    let c::Ask::Propose { project, action: c::ProposeAction::Batch { tasks }, reason } = f::act_ask(&root, call) else {
        panic!("proposed chat")
    };
    assert_eq!(*project, f::PROJECT);
    assert_eq!(reason.bytes(), b"");
    assert_eq!(
        tasks.get(0).expect("one chat").llm.as_ref().expect("choice").main,
        f::model_effort(f::MODEL_NAME, Some(f::EFFORT_NAME))
    );
}
#[test]
fn unknown_chat_model_names_the_usage_error() {
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let call = root.submit(&[
        "chat",
        "start",
        "--template",
        "chat",
        "hello",
        "--project",
        "shop",
        "--model",
        "unknown-model",
        "--key",
        "unknown",
    ]);
    assert!(root.sends.is_empty());
    let answer = root.answer(call).expect("usage error");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (1, b"--model unknown-model: not among the models you may choose in this project\n".as_slice())
    );
}
#[test]
fn unknown_chat_effort_names_the_usage_error() {
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let call = root.submit(&[
        "chat",
        "start",
        "--template",
        "chat",
        "hello",
        "--project",
        "shop",
        "--model",
        "chosen-model",
        "--effort",
        "unknown-effort",
        "--key",
        "unknown",
    ]);
    assert!(root.sends.is_empty());
    let answer = root.answer(call).expect("usage error");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (1, b"--effort unknown-effort: not an effort chosen-model declares; it declares high\n".as_slice())
    );
}
#[test]
fn chat_model_lookup_is_scoped_to_the_project() {
    let mut me = f::choice_me(f::CHAT_BUDGET);
    let mut other = me.projects.get(0).expect("project").clone();
    other.project = f::PROJECT + 1;
    other.name = f::document_text(b"other");
    other.models.clear();
    let mut projects = List::with_capacity(2);
    projects.push(me.projects.get(0).expect("project").clone()).expect("first");
    projects.push(other).expect("other");
    me.projects = projects;
    let mut root = f::choice_root(me);
    let call = root.submit(&[
        "chat",
        "start",
        "--template",
        "chat",
        "hello",
        "--project",
        "other",
        "--model",
        "chosen-model",
        "--key",
        "other",
    ]);
    assert!(root.sends.is_empty());
    let answer = root.answer(call).expect("usage error");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (1, b"--model chosen-model: not among the models you may choose in this project\n".as_slice())
    );
}
#[test]
fn start_and_amend_require_a_model_for_main_speed() {
    use crate::jig::{argv::Usage, rows};
    for (base, tool, argument) in [
        (CHAT_START, rows::CHAT_CREATE_AT, 3),
        (super::goal_template::START, rows::GOAL_START_AT, 8),
        (&["task", "amend", "41", "--rev", "7", "because"][..], rows::AMEND_AT, 10),
    ] {
        let expected = Usage::Missing { tool, form: 0, argument };
        let argv = f::extended(base, &["--speed", "fast"]);
        assert_eq!(f::parse(argv.as_slice()), Err(expected));

        let complete = f::extended(argv.as_slice(), &["--model", "chosen-model"]);
        let call = f::call(complete.as_slice());
        let bytes = crate::jig::json::write_call(crate::table::TOOLS, &call).unwrap();
        let mut record: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        record["arguments"].as_object_mut().unwrap().remove("model").unwrap();
        let bytes = serde_json::to_vec(&record).unwrap();
        assert_eq!(f::json(&bytes), Err(expected));
    }
}

#[test]
fn chat_effort_requires_a_model() {
    assert_eq!(
        f::parse(&[
            "chat",
            "start",
            "--template",
            "chat",
            "hello",
            "--project",
            "shop",
            "--effort",
            "high",
            "--key",
            "effort"
        ]),
        Err(crate::jig::argv::Usage::Missing { tool: 8, form: 0, argument: 3 })
    );
}
#[test]
fn chat_model_refuses_stdin() {
    assert_eq!(
        f::parse(&[
            "chat",
            "start",
            "--template",
            "chat",
            "hello",
            "--project",
            "shop",
            "--model",
            "-",
            "--key",
            "model"
        ]),
        Err(crate::jig::argv::Usage::Kind { tool: 8, form: 0, argument: 3 })
    );
}
#[test]
fn chat_effort_refuses_stdin() {
    assert_eq!(
        f::parse(&[
            "chat",
            "start",
            "--template",
            "chat",
            "hello",
            "--project",
            "shop",
            "--model",
            "chosen-model",
            "--effort",
            "-",
            "--key",
            "model"
        ]),
        Err(crate::jig::argv::Usage::Kind { tool: 8, form: 0, argument: 4 })
    );
}
#[test]
fn chat_choice_roundtrips_through_json() {
    let call = f::call(f::MODEL_CHAT);
    let json = crate::jig::json::write_call(crate::table::TOOLS, &call).expect("call JSON");
    assert_eq!(f::from_json(&json), call);
}

#[test]
fn json_chat_effort_requires_a_model() {
    assert_eq!(
        f::json(
            br#"{"tool":"chat start","arguments":{"template":"chat","project":"shop","text":"hello","effort":"high","key":"effort"}}"#
        ),
        Err(crate::jig::argv::Usage::Missing { tool: 8, form: 0, argument: 3 })
    );
}

#[test]
fn a_long_unknown_model_prints_a_json_usage_error() {
    let name = "x".repeat(4096);
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let call = root.submit(&[
        "chat",
        "start",
        "--template",
        "chat",
        "hello",
        "--project",
        "shop",
        "--model",
        &name,
        "--key",
        "long",
        "--json",
    ]);
    assert!(root.sends.is_empty());
    let answer = root.answer(call).expect("usage error");
    assert_eq!(answer.status, 1);
    let name = answer
        .stderr
        .strip_prefix(b"{\"error\":\"--model ")
        .expect("prefix")
        .strip_suffix(b"...: not among the models you may choose in this project\"}")
        .expect("cut marker");
    assert_eq!(name, "x".repeat(256).as_bytes());
}

#[test]
fn a_model_name_requires_utf8() {
    assert_eq!(
        crate::table::parse(&[
            b"chat",
            b"start",
            b"--template",
            b"chat",
            b"hello",
            b"--project",
            b"shop",
            b"--model",
            b"\xff",
            b"--key",
            b"invalid"
        ]),
        Err(crate::jig::argv::Usage::Kind { tool: 8, form: 0, argument: 3 })
    );
}

#[test]
fn model_names_follow_the_text_bound() {
    let mut limits = crate::limits::tools();
    limits.words = 4;
    for name in [b"name".as_slice(), b"names".as_slice()] {
        let parsed = crate::jig::argv::parse(
            crate::table::TOOLS,
            &[
                b"chat",
                b"start",
                b"--template",
                b"chat",
                b"hi",
                b"--project",
                b"shop",
                b"--key",
                b"bound",
                b"--model",
                name,
            ],
            &limits,
        );
        if name.len() == 4 {
            parsed.expect("model at bound");
        } else {
            assert_eq!(parsed, Err(crate::jig::argv::Usage::Long { tool: 8, form: 0, argument: 3 }));
        }
    }
}

#[test]
fn effort_names_follow_the_text_bound() {
    let mut limits = crate::limits::tools();
    limits.words = 4;
    for name in [b"name".as_slice(), b"names".as_slice()] {
        let parsed = crate::jig::argv::parse(
            crate::table::TOOLS,
            &[
                b"chat",
                b"start",
                b"--template",
                b"chat",
                b"hi",
                b"--project",
                b"shop",
                b"--key",
                b"bound",
                b"--model",
                b"ok",
                b"--effort",
                name,
            ],
            &limits,
        );
        if name.len() == 4 {
            parsed.expect("effort at bound");
        } else {
            assert_eq!(parsed, Err(crate::jig::argv::Usage::Long { tool: 8, form: 0, argument: 4 }));
        }
    }
}
#[test]
fn chat_choice_roundtrips_through_printing() {
    let call = f::call(f::EFFORTLESS_CHAT);
    assert_eq!(f::printed(&call), crate::jig::call::Parsed::Call { call, json: false });
}
#[test]
fn chat_sends_no_effort_for_an_effortless_model() {
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let call = root.submit(f::EFFORTLESS_CHAT);
    assert_eq!(
        f::chat_task(&root, call).llm.as_ref().expect("choice").main,
        f::model_effort(f::EFFORTLESS_MODEL_NAME, None)
    );
}
#[test]
fn chat_takes_the_models_default_effort() {
    let mut root = f::choice_root(me_with_default_effort());
    let call = root.submit(&[
        "chat",
        "start",
        "--template",
        "chat",
        "hello",
        "--project",
        "shop",
        "--model",
        "chosen-model",
        "--key",
        "effort",
    ]);
    assert_eq!(
        f::chat_task(&root, call).llm.as_ref().expect("choice").main,
        f::model_effort(f::MODEL_NAME, Some(b"high"))
    );
    let explicit = root.submit(&[
        "chat",
        "start",
        "--template",
        "chat",
        "hello",
        "--project",
        "shop",
        "--model",
        "chosen-model",
        "--effort",
        "low",
        "--key",
        "explicit",
    ]);
    assert_eq!(
        f::chat_task(&root, explicit).llm.as_ref().expect("choice").main,
        f::model_effort(f::MODEL_NAME, Some(b"low"))
    );
}
#[test]
fn unknown_model_control_bytes_are_cut() {
    for name in ["safe\u{1b}unsafe", "safe\u{7f}unsafe", "safe\u{80}unsafe"] {
        let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
        let call = root.submit(&[
            "chat",
            "start",
            "--template",
            "chat",
            "hello",
            "--project",
            "shop",
            "--model",
            name,
            "--key",
            "control",
        ]);
        let answer = root.answer(call).expect("usage error");
        assert_eq!(answer.stderr.as_ref(), b"--model safe...: not among the models you may choose in this project\n");
    }
}
#[test]
fn unknown_model_echo_keeps_a_utf8_boundary() {
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let mut name = "x".repeat(255);
    name.push('é');
    let call = root.submit(&[
        "chat",
        "start",
        "--template",
        "chat",
        "hello",
        "--project",
        "shop",
        "--model",
        &name,
        "--key",
        "unicode",
    ]);
    let answer = root.answer(call).expect("usage error");
    let echo = answer
        .stderr
        .strip_prefix(b"--model ")
        .expect("prefix")
        .strip_suffix(b"...: not among the models you may choose in this project\n")
        .expect("cut marker");
    assert_eq!(echo, "x".repeat(255).as_bytes());
}

#[test]
fn chat_replaces_subagents_in_order_with_their_efforts() {
    let mut me = f::choice_me(f::CHAT_BUDGET);
    let models = &mut me.projects.get_mut(0).expect("project").models;
    let efforts = models.get(0).expect("model with efforts").efforts.clone();
    let child = models.get_mut(1).expect("second model");
    child.name = f::act_text(b"provider:child");
    child.efforts = efforts;
    let mut root = f::choice_root(me);
    let argv = subagent_words(&["provider:child:high", "chosen-model:high"]);
    let call = root.submit(argv.as_slice());
    let choice = f::chat_task(&root, call).llm.as_ref().expect("choice");
    assert_eq!(choice.subagents.len(), 2);
    assert_eq!(choice.subagents.get(0), Some(&f::model_effort(b"provider:child", Some(b"high"))));
    assert_eq!(choice.subagents.get(1), Some(&f::model_effort(f::MODEL_NAME, Some(f::EFFORT_NAME))));
    assert_eq!(choice.main, f::model_effort(f::MODEL_NAME, Some(f::EFFORT_NAME)));
    assert_eq!(choice.account, f::prior_choice().account);
}

#[test]
fn chat_subagent_without_efforts_sends_none() {
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let argv = subagent_words(&["plain-model"]);
    let call = root.submit(argv.as_slice());
    let subagents = &f::chat_task(&root, call).llm.as_ref().expect("choice").subagents;
    assert_eq!(subagents.len(), 1);
    assert_eq!(subagents.get(0), Some(&f::model_effort(f::EFFORTLESS_MODEL_NAME, None)));
}

#[test]
fn chat_subagent_takes_the_models_default_effort() {
    let mut root = f::choice_root(me_with_default_effort());
    let argv = subagent_words(&["chosen-model", "plain-model"]);
    let call = root.submit(argv.as_slice());
    assert_eq!(
        f::chat_task(&root, call).llm.as_ref().expect("choice").subagents.as_slice(),
        &[f::model_effort(f::MODEL_NAME, Some(b"high")), f::model_effort(f::EFFORTLESS_MODEL_NAME, None)]
    );
}

#[test]
fn amend_takes_the_default_instead_of_the_previous_effort() {
    let mut task = f::choice_task(c::Admission::Allowed);
    task.llm.as_mut().expect("prior choice").main = f::model_effort(f::MODEL_NAME, Some(b"low"));
    let (root, call) =
        f::send_choice_amend(&["task", "amend", "41", "--rev", "7", "--model", "chosen-model", "because"], task);
    let c::Ask::Amend { change, .. } = f::act_ask(&root, call) else { panic!("amend") };
    assert_eq!(change.llm.as_ref().expect("choice").main, f::model_effort(f::MODEL_NAME, Some(f::EFFORT_NAME)));
}

const CHAT_START: &[&str] =
    &["chat", "start", "--template", "chat", "hello", "--project", "shop", "--key", "chat-speed"];

fn with_speed_offer(mut me: c::Me, subagent: &[u8]) -> c::Me {
    let models = &mut me.projects.get_mut(0).unwrap().models;
    let mut fast = f::speed_offer(b"fast");
    fast.also = List::from_boxed(Box::new([f::act_text(b"turbo")]));
    let main = models.get_mut(0).unwrap();
    main.name = f::act_text(b"gpt-6.2-sol");
    main.speeds = List::from_boxed(Box::new([fast, f::speed_offer(b"ultrafast")]));
    let subagent_model = models.get_mut(1).unwrap();
    subagent_model.name = f::act_text(subagent);
    subagent_model.efforts = List::from_boxed(Box::new([f::act_text(b"medium")]));
    subagent_model.speeds = List::from_boxed(Box::new([f::speed_offer(b"fast")]));
    me
}

#[test]
fn starts_send_named_speeds_from_argv_and_json() {
    for (base, me, subagent, selection, speed) in [
        (
            super::goal_template::START,
            super::goal_template::goal_me(),
            "gpt-6.1-sol",
            "gpt-6.1-sol:medium",
            "gpt-6.1-sol:fast",
        ),
        (CHAT_START, f::choice_me(f::CHAT_BUDGET), "acme:model-x", "acme:model-x:medium", "acme:model-x:fast"),
    ] {
        let argv = f::extended(
            base,
            &[
                "--model",
                "gpt-6.2-sol",
                "--effort",
                "high",
                "--speed",
                "ultrafast",
                "--sub-agent",
                selection,
                "--sub-agent-speed",
                speed,
            ],
        );
        let call = f::call(argv.as_slice());
        let bytes = crate::jig::json::write_call(crate::table::TOOLS, &call).expect("call JSON");
        let record: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(record["arguments"]["speed"], "ultrafast");
        assert_eq!(record["arguments"]["sub_agent_speed"][0], speed);
        let decoded = f::from_json(&bytes);
        assert_eq!(decoded, call);
        let mut main = f::model_effort(b"gpt-6.2-sol", Some(b"high"));
        main.speed = Some(f::act_text(b"ultrafast"));
        let mut child = f::model_effort(subagent.as_bytes(), Some(b"medium"));
        child.speed = Some(f::act_text(b"fast"));
        for call in [call, decoded] {
            let mut root = f::choice_root(with_speed_offer(me.clone(), subagent.as_bytes()));
            let sent = root.submit_prepared(call, false, None);
            let choice = f::chat_task(&root, sent).llm.as_ref().unwrap();
            assert_eq!(choice.main, main);
            assert_eq!(choice.subagents.as_slice(), &[child.clone()]);
        }
    }
}

#[test]
fn standard_is_a_speed_even_without_faster_speeds() {
    let argv = f::extended(
        f::EFFORTLESS_CHAT,
        &["--speed", "standard", "--sub-agent", "plain-model", "--sub-agent-speed", "plain-model:standard"],
    );
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let call = root.submit(argv.as_slice());
    let llm = f::chat_task(&root, call).llm.as_ref().unwrap();
    let mut expected = f::model_effort(b"plain-model", None);
    expected.speed = Some(f::act_text(b"standard"));
    assert_eq!(llm.main, expected);
    assert_eq!(llm.subagents.as_slice(), &[expected]);
}

#[test]
fn starts_refuse_each_speed_flag_before_sending() {
    for (extra, expected) in [
        (
            &["--model", "gpt-6.2-sol", "--speed", "turbo"][..],
            "--speed turbo: not a speed gpt-6.2-sol declares; it declares fast, ultrafast",
        ),
        (
            &["--model", "gpt-6.2-sol", "--sub-agent-speed", "gpt-6.1-sol:fast"][..],
            "--sub-agent-speed gpt-6.1-sol:fast: gpt-6.1-sol is not a sub-agent --sub-agent names",
        ),
        (
            &[
                "--model",
                "gpt-6.2-sol",
                "--sub-agent",
                "gpt-6.1-sol:medium",
                "--sub-agent-speed",
                "gpt-6.1-sol:ultrafast",
            ][..],
            "--sub-agent-speed gpt-6.1-sol:ultrafast: ultrafast is not a speed gpt-6.1-sol declares; it declares fast",
        ),
        (
            &[
                "--model",
                "gpt-6.2-sol",
                "--sub-agent",
                "gpt-6.1-sol",
                "--sub-agent-speed",
                "gpt-6.1-sol:fast",
                "--sub-agent-speed",
                "gpt-6.1-sol:standard",
            ][..],
            "--sub-agent-speed gpt-6.1-sol:standard: gpt-6.1-sol already has a speed",
        ),
    ] {
        let mut chat = f::choice_me(f::CHAT_BUDGET);
        chat.projects.get_mut(0).unwrap().templates.get_mut(0).unwrap().llm.as_mut().unwrap().subagents =
            List::from_boxed(Box::new([f::model_effort(b"gpt-6.1-sol", Some(b"medium"))]));
        for (base, me) in [(CHAT_START, chat), (super::goal_template::START, super::goal_template::goal_me())] {
            for json in [false, true] {
                let mut root = f::choice_root(with_speed_offer(me.clone(), b"gpt-6.1-sol"));
                let argv = f::extended(base, extra);
                let argv = f::extended(argv.as_slice(), if json { f::JSON_FLAG } else { &[] });
                let call = root.submit(argv.as_slice());
                assert!(root.sends.is_empty());
                let answer = root.answer(call).unwrap();
                assert_eq!(answer.status, 1);
                assert!(answer.stdout.is_empty());
                if json {
                    let record: serde_json::Value = serde_json::from_slice(&answer.stderr).unwrap();
                    assert_eq!(record["error"], expected);
                } else {
                    assert_eq!(answer.stderr.strip_suffix(b"\n").unwrap(), expected.as_bytes());
                }
            }
        }
    }
    let argv = f::extended(f::EFFORTLESS_CHAT, &["--speed", "fast"]);
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let call = root.submit(argv.as_slice());
    assert!(root.sends.is_empty());
    let answer = root.answer(call).unwrap();
    assert_eq!(answer.status, 1);
    assert_eq!(answer.stderr.as_ref(), b"--speed fast: not a speed plain-model declares; it declares none\n");
}

#[test]
fn goals_refuse_each_model_flag_in_text_and_json_before_sending() {
    for (extra, expected) in [
        (
            &["--model", "unoffered-model"][..],
            "--model unoffered-model: not among the models you may choose in this project",
        ),
        (
            &["--model", "chosen-model", "--effort", "max"][..],
            "--effort max: not an effort chosen-model declares; it declares high",
        ),
        (
            &["--model", "chosen-model", "--sub-agent", "unoffered-model:low"][..],
            "--sub-agent unoffered-model:low: unoffered-model is not among the models you may choose in this project",
        ),
        (
            &["--model", "chosen-model", "--sub-agent", "plain-model:max"][..],
            "--sub-agent plain-model:max: max is not an effort plain-model declares; it declares low, medium",
        ),
        (
            &["--model", "chosen-model", "--sub-agent", "chosen-model:high", "--sub-agent", "chosen-model"][..],
            "--sub-agent chosen-model: chosen-model is already a sub-agent",
        ),
        (
            &["--model", "empty-model", "--effort", "high"][..],
            "--effort high: not an effort empty-model declares; it declares none",
        ),
    ] {
        for json in [false, true] {
            let mut me = super::goal_template::goal_me();
            let models = &mut me.projects.get_mut(0).unwrap().models;
            let mut empty = models.get(1).unwrap().clone();
            empty.name = f::act_text(b"empty-model");
            let mut offered = List::with_capacity(3);
            offered.push(models.get(0).unwrap().clone()).unwrap();
            let mut child = models.get(1).unwrap().clone();
            child.efforts = List::from_boxed(Box::new([f::act_text(b"low"), f::act_text(b"medium")]));
            offered.push(child).unwrap();
            offered.push(empty).unwrap();
            *models = offered;
            let mut root = f::choice_root(me);
            let argv = f::extended(super::goal_template::START, extra);
            let argv = f::extended(argv.as_slice(), if json { &["--json"] } else { &[] });
            let call = root.submit(argv.as_slice());
            assert!(root.sends.is_empty());
            let answer = root.answer(call).unwrap();
            assert_eq!(answer.status, 1);
            assert!(answer.stdout.is_empty());
            let words = if json {
                answer.stderr.strip_prefix(b"{\"error\":\"").unwrap().strip_suffix(b"\"}").unwrap()
            } else {
                answer.stderr.strip_suffix(b"\n").unwrap()
            };
            assert_eq!(words, expected.as_bytes());
        }
    }
}

#[test]
fn chat_subagent_validation_sends_nothing() {
    for (subagents, expected) in [
        (
            ["unknown-model", "plain-model"],
            b"--sub-agent unknown-model: unknown-model is not among the models you may choose in this project\n"
                .as_slice(),
        ),
        (
            ["chosen-model:low", "plain-model"],
            b"--sub-agent chosen-model:low: low is not an effort chosen-model declares; it declares high\n".as_slice(),
        ),
        (
            ["plain-model:high", "chosen-model:high"],
            b"--sub-agent plain-model:high: high is not an effort plain-model declares; it declares none\n".as_slice(),
        ),
        (
            ["chosen-model:high", "chosen-model:high"],
            b"--sub-agent chosen-model:high: chosen-model is already a sub-agent\n".as_slice(),
        ),
        (
            ["chosen-model:high", "chosen-model:low"],
            b"--sub-agent chosen-model:low: chosen-model is already a sub-agent\n".as_slice(),
        ),
    ] {
        let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
        let argv = subagent_words(&subagents);
        let call = root.submit(argv.as_slice());
        assert!(root.sends.is_empty());
        let answer = root.answer(call).expect("usage error");
        assert_eq!((answer.status, answer.stderr.as_ref()), (1, expected));
    }
}

#[test]
fn chat_subagents_require_an_explicit_main_model() {
    for me in [f::choice_me(f::CHAT_BUDGET), f::chat_me(f::CHAT_BUDGET)] {
        let mut root = f::choice_root(me);
        let call = root.submit(&[
            "chat",
            "start",
            "--template",
            "chat",
            "hello",
            "--project",
            "shop",
            "--sub-agent",
            "plain-model",
            "--key",
            "subagent",
        ]);
        assert!(root.sends.is_empty());
        let answer = root.answer(call).expect("usage error");
        assert_eq!((answer.status, answer.stderr.as_ref()), (1, b"--sub-agent needs --model\n".as_slice()));
    }
}

#[test]
fn chat_subagent_lookup_is_scoped_to_the_project() {
    let mut me = f::choice_me(f::CHAT_BUDGET);
    let mut other = me.projects.get(0).expect("project").clone();
    other.project = f::PROJECT + 1;
    other.name = f::document_text(b"other");
    other.models.get_mut(1).expect("other model").name = f::act_text(b"other-model");
    let mut projects = List::with_capacity(2);
    projects.push(me.projects.get(0).expect("project").clone()).expect("first project");
    projects.push(other).expect("other project");
    me.projects = projects;
    let mut root = f::choice_root(me);
    let argv = subagent_words(&["other-model"]);
    let call = root.submit(argv.as_slice());
    assert!(root.sends.is_empty());
    let answer = root.answer(call).expect("usage error");
    assert_eq!(
        (answer.status, answer.stderr.as_ref()),
        (
            1,
            b"--sub-agent other-model: other-model is not among the models you may choose in this project\n".as_slice()
        )
    );
}

#[test]
fn chat_subagents_can_replace_an_absent_template_choice() {
    let mut me = f::choice_me(f::CHAT_BUDGET);
    me.projects.get_mut(0).expect("project").templates.get_mut(0).expect("template").llm = None;
    let mut root = f::choice_root(me);
    let argv = subagent_words(&["plain-model"]);
    let call = root.submit(argv.as_slice());
    let choice = f::chat_task(&root, call).llm.as_ref().expect("choice");
    assert_eq!(choice.account, None);
    assert_eq!(choice.subagents.len(), 1);
    assert_eq!(choice.subagents.get(0), Some(&f::model_effort(f::EFFORTLESS_MODEL_NAME, None)));
}

#[test]
fn chat_subagents_roundtrip_through_json_and_printing() {
    let argv = subagent_words(&["chosen-model:high", "plain-model"]);
    let call = f::call(argv.as_slice());
    let json = crate::jig::json::write_call(crate::table::TOOLS, &call).expect("call JSON");
    assert_eq!(f::from_json(&json), call);
    assert_eq!(f::printed(&call), crate::jig::call::Parsed::Call { call, json: false });
}

#[test]
fn chat_subagents_are_bounded_by_jigs_model_limit() {
    let mut argv: List<&[u8]> = List::with_capacity(9 + 2 * (jig_domain_tasks::MODELS + 1));
    for word in
        [b"chat".as_slice(), b"start", b"--template", b"chat", b"hello", b"--project", b"shop", b"--key", b"bound"]
    {
        argv.push(word).expect("base words");
    }
    for _ in 0..jig_domain_tasks::MODELS {
        argv.push(b"--sub-agent").expect("flag at bound");
        argv.push(b"plain-model").expect("value at bound");
    }
    crate::table::parse(argv.as_slice()).expect("sub-agents at bound");
    argv.push(b"--sub-agent").expect("flag past bound");
    argv.push(b"plain-model").expect("value past bound");
    assert_eq!(
        crate::table::parse(argv.as_slice()),
        Err(crate::jig::argv::Usage::Many { tool: 8, form: 0, argument: 5 })
    );
}

fn me_with_default_effort() -> c::Me {
    let mut me = f::choice_me(f::CHAT_BUDGET);
    let model = me.projects.get_mut(0).expect("project").models.get_mut(0).expect("model");
    model.efforts = List::with_capacity(2);
    model.efforts.push(f::act_text(b"low")).expect("low effort");
    model.efforts.push(f::act_text(b"high")).expect("high effort");
    model.effort = Some(f::act_text(b"high"));
    me
}

fn subagent_words(subagents: &[&'static str]) -> List<&'static str> {
    const WORDS: u32 = 18;
    let mut words = List::with_capacity(WORDS);
    for word in f::MODEL_CHAT {
        words.push(*word).expect("base words");
    }
    for subagent in subagents {
        words.push("--sub-agent").expect("sub-agent flag");
        words.push(*subagent).expect("sub-agent value");
    }
    words
}

#[test]
fn chats_model_flag_removes_the_templates_later_choice() {
    let mut root = f::choice_root(f::choice_me(f::CHAT_BUDGET));
    let call = root.submit(f::MODEL_CHAT);
    assert_eq!(f::chat_task(&root, call).llm.as_ref().unwrap().later, None);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the echo test assembles supplied names and their bounded expected words")]
fn every_model_flag_echo_is_bounded() {
    for (name, cut) in
        [("x".repeat(257), format!("{}...", "x".repeat(256))), ("safe\u{1b}unsafe".into(), "safe...".into())]
    {
        let with_effort = format!("{name}:max");
        let low = format!("{name}:low");
        let speed = format!("gpt-6.1-sol:{name}");
        let speed_cut =
            if name.len() > 256 { format!("gpt-6.1-sol:{}...", "x".repeat(244)) } else { format!("gpt-6.1-sol:{cut}") };
        for (extra, expected) in [
            (
                vec!["--model", name.as_str()],
                format!("--model {cut}: not among the models you may choose in this project"),
            ),
            (
                vec!["--model", "chosen-model", "--effort", name.as_str()],
                format!("--effort {cut}: not an effort chosen-model declares; it declares high"),
            ),
            (
                vec!["--model", "chosen-model", "--sub-agent", with_effort.as_str()],
                format!("--sub-agent {cut}: {cut} is not among the models you may choose in this project"),
            ),
        ] {
            let mut root = f::choice_root(super::goal_template::goal_me());
            let argv = f::extended(super::goal_template::START, &extra);
            let call = root.submit(argv.as_slice());
            assert!(root.sends.is_empty());
            let answer = root.answer(call).unwrap();
            assert_eq!(answer.status, 1);
            assert_eq!(answer.stderr.strip_suffix(b"\n").unwrap(), expected.as_bytes());
        }
        for (extra, expected) in [
            (
                vec!["--model", "gpt-6.2-sol", "--speed", name.as_str()],
                format!("--speed {cut}: not a speed gpt-6.2-sol declares; it declares fast, ultrafast"),
            ),
            (
                vec!["--model", "gpt-6.2-sol", "--sub-agent", "gpt-6.1-sol", "--sub-agent-speed", speed.as_str()],
                format!("--sub-agent-speed {speed_cut}: {cut} is not a speed gpt-6.1-sol declares; it declares fast"),
            ),
        ] {
            let mut root = f::choice_root(with_speed_offer(super::goal_template::goal_me(), b"gpt-6.1-sol"));
            let argv = f::extended(super::goal_template::START, &extra);
            let call = root.submit(argv.as_slice());
            assert!(root.sends.is_empty());
            let answer = root.answer(call).unwrap();
            assert_eq!(answer.status, 1);
            assert_eq!(answer.stderr.strip_suffix(b"\n").unwrap(), expected.as_bytes());
        }
        for (extra, expected) in [
            (
                vec!["--model", name.as_str(), "--effort", "max"],
                format!("--effort max: not an effort {cut} declares; it declares low, {cut}"),
            ),
            (
                vec!["--model", "chosen-model", "--sub-agent", with_effort.as_str()],
                format!("--sub-agent {cut}: max is not an effort {cut} declares; it declares low, {cut}"),
            ),
            (
                vec!["--model", "chosen-model", "--sub-agent", name.as_str(), "--sub-agent", low.as_str()],
                format!("--sub-agent {cut}: {cut} is already a sub-agent"),
            ),
        ] {
            let mut me = super::goal_template::goal_me();
            let model = me.projects.get_mut(0).unwrap().models.get_mut(1).unwrap();
            model.name = f::act_text(name.as_bytes());
            model.efforts = List::from_boxed(Box::new([f::act_text(b"low"), f::act_text(name.as_bytes())]));
            let mut root = f::choice_root(me);
            let argv = f::extended(super::goal_template::START, &extra);
            let call = root.submit(argv.as_slice());
            assert!(root.sends.is_empty());
            let answer = root.answer(call).unwrap();
            assert_eq!(answer.status, 1);
            assert_eq!(answer.stderr.strip_suffix(b"\n").unwrap(), expected.as_bytes());
        }
    }
}
