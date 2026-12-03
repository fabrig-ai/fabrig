//! Chat template selection (temper/docs/design/client/ctl/tools-acts.md, 1, and temper/docs/design/client/ctl/results.md, 3).
use crate::tests::fixtures as f;
use jig_client::{contract as c, shapes};
use skein_lib::List;

const TEMPLATE_CHAT: &[&str] =
    &["chat", "start", "--project", "shop", "--template", "5", "hello", "--key", "template-chat"];

fn template_me() -> c::Me {
    let mut me = f::choice_me(f::CHAT_BUDGET);
    let project = me.projects.get_mut(0).expect("project");
    let asking = project.templates.get(0).expect("Ask temper").clone();
    let chat = project.templates.get(1).expect("stock chat").clone();
    let goal = c::Template {
        number: 2,
        name: None,
        shown: f::document_text(b"Goal"),
        flags: c::TaskFlags { conversation: false, ..chat.flags },
        ..chat.clone()
    };
    project.templates = List::from_boxed(Box::new([chat, goal, asking]));
    me
}

fn select(template: &str) -> List<&str> {
    let mut argv = f::extended(TEMPLATE_CHAT, &[]);
    *argv.get_mut(5).expect("template selector") = template;
    argv
}

#[test]
fn chat_start_names_a_chat_template() {
    for (number, template) in [(5, "5"), (5, "ask-temper"), (33, "ask-temper"), (33, "33")] {
        let mut me = template_me();
        me.projects.get_mut(0).unwrap().templates.get_mut(2).unwrap().number = number;
        let expected =
            shapes::chat_from(&me, f::PROJECT, number, f::call_words(TEMPLATE_CHAT, 2)).expect("named shape");
        let mut root = f::choice_root(me);
        let call = root.submit(select(template).as_slice());
        assert!(root.reads.is_empty() && root.family_reads.is_empty());
        assert_eq!(f::act_ask(&root, call), &expected);
        assert_eq!(f::chat_task(&root, call).executor, c::Executor::Agent { charter: 11 });
        let tasks = List::from_boxed(Box::new([f::TASK]));
        root.done(call, c::Outcome::Made { what: c::Made::Tasks { tasks } });
        let answer = root.answer(call).expect("template answered");
        assert_eq!((answer.status, answer.stdout.as_ref()), (0, b"done: task 41, chat\n".as_slice()));
    }
}

fn offered_me() -> c::Me {
    let mut me = template_me();
    let project = me.projects.get_mut(0).expect("shop");
    project.name = f::document_text(b"acme");
    let chat = project.templates.get(0).expect("stock chat").clone();
    let design = c::Template {
        number: 6,
        name: Some(b"design-session".as_slice().into()),
        shown: f::document_text(b"Design session"),
        executor: c::TemplateExecutor::Charter(12),
        ..chat.clone()
    };
    let custom = c::Template {
        number: 37,
        name: Some(b"support".as_slice().into()),
        shown: f::document_text(b"Support"),
        executor: c::TemplateExecutor::Charter(35),
        ..chat
    };
    let mut templates = List::with_capacity(5);
    for template in &project.templates {
        templates.push(template.clone()).unwrap();
    }
    templates.push(design).unwrap();
    templates.push(custom).unwrap();
    project.templates = templates;
    project.creating.as_mut().unwrap().within.charters = List::from_boxed(Box::new([1, 11, 12, 35]));
    me.charters = List::from_boxed(Box::new([c::MeCharter { number: 35, name: b"support".as_slice().into() }]));
    me
}

fn rejected_with_catalog(template: &str, page: jig_client::Readout, suffix: &str) {
    let mut root = f::choice_root(offered_me());
    root.stock_ways = false;
    root.pending_reads.push(root.next.checked_add(1).expect("call number"));
    let call = root.submit(&["chat", "start", "--project", "1", "--template", template, "hello", "--key", "refused"]);
    let read = &root.family_reads.get(&call).expect("refusal reads Ways").1;
    assert_eq!(crate::tests::way::catalog_read(read), Some(f::PROJECT));
    assert!(root.sends.is_empty());
    assert!(root.answer(call).is_none());
    root.serve_readout(call, page);
    let answer = root.answer(call).expect("refusal answered");
    assert_eq!(answer.status, 1);
    assert!(answer.stdout.is_empty());
    let expected = skein_lib::bytes::concat(&[
        b"chat start: --template starts Ask temper alone, and ",
        template.as_bytes(),
        b" is no Ask temper template; start a chat with no --template, or work with work start --way NAME: ",
        suffix.as_bytes(),
        b"\n",
    ]);
    assert_eq!(answer.stderr, expected);
    assert!(root.sends.is_empty() && root.saved.is_empty());
    assert!(root.notices.is_empty());
}

#[test]
fn chat_start_refuses_offered_templates_with_the_projects_ways() {
    use temper_client_protocol_wire::{self as wire, v1 as w};
    use w::Record;
    let stock = w::Ways {
        state: w::WaysState::Stock,
        refused: None,
        offered: List::from_boxed(Box::new(["change", "goal", "milestone"].map(|way| w::OfferedWay {
            name: way.as_bytes().into(),
            start: None,
            inputs: List::with_capacity(0),
            headline: way.as_bytes().into(),
            line: None,
            default: false,
            ignored: List::with_capacity(0),
        }))),
        ignored: List::with_capacity(0),
    };
    let record = stock.encode(&w::CEILINGS).expect("stock Ways read");
    for template in ["chat", "1", "design-session", "support", "37", "2"] {
        let page = jig_client::Readout::Family { family: wire::FORGE, record: Some(record.clone()) };
        rejected_with_catalog(template, page, "acme offers change, goal, milestone");
    }
    let own = w::WaysState::Own(w::OwnWays { revision: 7, source: b".temper/ways.toml".as_slice().into() });
    rejected_with_catalog("support", crate::tests::way::catalog_page(own, true), "acme offers hand-it-over");
}

#[test]
fn chat_start_refuses_an_offered_template_even_when_ways_are_unreadable() {
    use temper_client_protocol_wire::v1 as w;
    let unread = crate::tests::way::catalog_page(w::WaysState::Unread, false);
    for page in [unread, jig_client::Readout::Limit] {
        rejected_with_catalog("chat", page, "temper ctl way list --project 1");
    }
}

fn refused(me: c::Me, template: &str, expected: &[u8]) {
    let mut root = f::choice_root(me);
    let call = root.submit(select(template).as_slice());
    assert!(root.sends.is_empty() && root.family_reads.is_empty());
    let answer = root.answer(call).expect("template refusal");
    assert_eq!((answer.status, answer.stderr.as_ref()), (1, expected));
}

#[test]
fn chat_start_refuses_a_template_not_offered() {
    for (template, expected) in [
        ("9", b"template 9 is no chat template of this project; its chat templates: 1 chat, 5 Ask temper\n".as_slice()),
        ("absent", b"temper ctl: no template is named absent; temper ctl settings show lists them; its chat templates: 1 chat, 5 Ask temper\n".as_slice()),
    ] {
        refused(template_me(), template, expected);
    }
}

#[test]
fn chat_start_names_a_template_and_a_model() {
    let me = template_me();
    let mut expected = shapes::chat_from(&me, f::PROJECT, 5, f::call_words(TEMPLATE_CHAT, 2)).expect("named shape");
    let c::Ask::Create { tasks, .. } = &mut expected else { panic!("chat creates") };
    let choice = tasks.get_mut(0).expect("chat").llm.as_mut().expect("template choice");
    choice.main = f::model_effort(f::MODEL_NAME, Some(f::EFFORT_NAME));
    choice.later = None;
    let mut root = f::choice_root(me);
    let call = root.submit(&[
        "chat",
        "start",
        "--project",
        "shop",
        "--template",
        "5",
        "hello",
        "--model",
        "chosen-model",
        "--effort",
        "high",
        "--key",
        "template-model",
    ]);
    assert_eq!(f::act_ask(&root, call), &expected);
}

#[test]
fn chat_start_lists_no_templates_when_none_are_chats() {
    let mut me = template_me();
    let project = me.projects.get_mut(0).expect("project");
    for index in 0..project.templates.len() {
        project.templates.get_mut(index).expect("template").flags.conversation = false;
    }
    refused(me, "9", b"template 9 is no chat template of this project; its chat templates: none\n");
}

#[test]
fn chat_start_lists_chat_templates_in_me_order() {
    let mut me = template_me();
    let project = me.projects.get_mut(0).expect("project");
    let mut templates = List::with_capacity(2);
    templates.push(project.templates.get(2).expect("asking").clone()).expect("first");
    templates.push(project.templates.get(0).expect("chat").clone()).expect("second");
    project.templates = templates;
    refused(me, "9", b"template 9 is no chat template of this project; its chat templates: 5 Ask temper, 1 chat\n");
}

#[test]
fn chat_start_refuses_a_template_number_past_u32() {
    refused(
        template_me(),
        "4294967296",
        b"template 4294967296 is no chat template of this project; its chat templates: 1 chat, 5 Ask temper\n",
    );
}

#[test]
fn chat_start_keeps_other_not_offered_failures() {
    let mut me = template_me();
    me.projects.get_mut(0).expect("project").creating = None;
    let mut root = f::choice_root(me);
    let call = root.submit(TEMPLATE_CHAT);
    assert!(root.sends.is_empty());
    let answer = root.answer(call).expect("not offered");
    assert_eq!((answer.status, answer.stderr.as_ref()), (1, b"chat not offered\n".as_slice()));
}
