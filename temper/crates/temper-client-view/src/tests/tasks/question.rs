//! Person tasks on the selected detail, in both shells (temper/docs/design/client/pages/tasks.md, 3.1).
use super::{
    SECOND, World, census_summary, contains, detail_watch, document, down, f, handles, has_style, node_at, row,
    running, said_in_order, shown_address, take_read, tasks_address, terminal_text, way,
};
use crate::look;
use jig_client::{Down, contract as c};
use skein_lib::{List, Queue, Time, Token, Wall, bytes::find};
use skein_ui::{Role, State, Tree};
use temper_client_domain::{
    self as d, Address, Request,
    address::{Filter, InboxDetail, NeedKey},
};
use temper_fixtures::{client_documents, first_run as run};

const NUMBER: u64 = 19;
const PIECE: u64 = f::INBOX_TASK;
const PIECE_TITLE: &[u8] = b"Ship the release";
const QUESTION: &[u8] = b"Ship now, or wait until the signing key is confirmed?";
const ASK: &[u8] = b"Ship now, or wait until the signing key is confirmed?\nThe staged release passed.\nSaw: Nightly still uses the old ref.\nChoice: Ship now (recommended)\nChoice: Wait for the key";
const ANSWER: &[u8] = b"Wait for the key";
const ANSWERER: u64 = 86;
const ASKED: Wall = Wall::from_nanos((22 * 3600 + 11 * 60) * SECOND);
const ENDED: Wall = Wall::from_nanos((22 * 3600 + 29 * 60) * SECOND);
const MINUTE: u64 = 60 * SECOND;

fn text(bytes: &[u8]) -> c::DocumentText {
    c::DocumentText::complete(run::text(bytes))
}

fn person(address: c::PersonAddress, words: &[u8]) -> c::Task {
    let mut task = document(false);
    task.chip.executor = match address {
        c::PersonAddress::Party(party) => c::ChipExecutor::Party { party },
        c::PersonAddress::Role(role) => c::ChipExecutor::Role { project: f::PROJECT, role },
    };
    task.chip.details.details.executor = c::Executor::Person(address);
    task.chip.title = text(b"The release choice");
    task.spec.specification.words = text(words);
    task.result_contract = c::TaskContractDocument::Report { words: 1024 };
    task.requester = c::Requester::Person(f::chat::PARTY);
    task.made = ASKED;
    task
}

fn place(w: &World, view: &mut crate::View, label: &[u8]) -> Box<[u8]> {
    let link = f::find(view.tree(), Role::Link, label).expect("link by its accessible name");
    crate::href(view, link, w.root.pages().me(w.root.client())).expect("link href")
}

fn fact(tree: &Tree, label: &[u8], value: &[u8]) {
    let label = f::find(tree, Role::Text, label).expect("fact label");
    let at = node_at(tree, label).checked_sub(1).expect("label follows its fact");
    assert!(tree.nodes()[at].styles.as_slice().contains(&look::TASKS_FACT));
    assert!(find(&f::node_text(tree, at), value).is_some(), "wanted {value:?}");
}

fn only_person_facts(tree: &Tree) {
    assert!(has_style(tree, look::TASKS_QUESTION));
    for what in [b"Model".as_slice(), b"Spent", b"Asked by", b"Result", b"Raw", b"Transcript, as each turn commits"] {
        assert!(!contains(tree, what), "no {what:?}");
    }
}

fn decision_watch(w: &World, out: &Queue<Request>) -> Token {
    let subject = d::forge::decided::watch(f::PROJECT, &w.env.limits.forge).expect("Why you subject");
    for request in out {
        if let Some(Down::Open { watch, subject: opened, .. }) = down(request)
            && *opened == subject
        {
            return *watch;
        }
    }
    panic!("watches this project's Why you facts")
}

fn text_chunk(task: u64, field: c::TaskTextField, bytes: &[u8]) -> c::ReadResult {
    c::ReadResult::Value(c::ReadValue::TaskText(Box::new(c::TaskText {
        task,
        field,
        from: 0,
        total: u64::try_from(bytes.len()).unwrap(),
        next: None,
        text: run::text(bytes),
    })))
}

#[test]
fn a_waiting_question_uses_its_whole_words_and_links_without_changing_the_census() {
    let mut limits = f::domain_limits();
    limits.client.domain.long_text = u32::try_from(ASK.len()).expect("whole fixture question fits");
    let (root, _, _) = f::root_at(Address::Accounts, &limits);
    let env = skein_lib::Env { now: Time::ZERO, wall: ENDED, limits };
    let mut w = World { root, env };
    let list_address = tasks_address(None);
    let (list, counts) = handles(&w.go(list_address.clone()));
    w.window(list, &[way(PIECE, PIECE_TITLE), row(21, b"Other work", b"alpha", running())]);
    w.deliver(counts, census_summary(0));
    let census = w.root.pages().tasks().unwrap();
    let rows = List::from_boxed(census.rows().unwrap().into());
    let counts = census.summary().unwrap().clone();

    let watch = detail_watch(&w.go(tasks_address(Some(NUMBER))));
    let mut task = person(c::PersonAddress::Party(f::chat::PARTY), b"Ship now, or wait until");
    task.spec.specification.words.cut = true;
    task.requester = c::Requester::Task(PIECE);
    let out = w.deliver(watch, c::Delivery::Task(Box::new(task)));
    let decided = decision_watch(&w, &out);
    f::needs::deliver_asked(&mut w.root, decided, None);
    let partial = f::browser_page_view(&w.root);
    assert!(!contains(partial.tree(), b"Ship now, or wait until"));
    assert!(!has_style(partial.tree(), look::TASKS_DETAIL_TITLE));
    assert!(!has_style(partial.tree(), look::NEED_BODY));
    let field = c::TaskTextField::Specification;
    let whole = take_read(&out, &c::Read::TaskText { task: NUMBER, field, from: 0 });
    w.answer(whole, text_chunk(NUMBER, field, ASK));
    let mut view = f::browser_page_view(&w.root);
    let tree = view.tree();
    only_person_facts(tree);
    assert!(f::find(tree, Role::Heading { level: 1 }, QUESTION).is_some());
    assert!(has_style(tree, look::TASKS_KIND_OPEN));
    assert!(has_style(tree, look::TASKS_WAITING));
    fact(tree, b"State", "Waiting on you · 18 min since 22:11".as_bytes());
    fact(tree, b"Asked", b"22:11");
    fact(tree, b"Why you", b"asked of you directly");
    fact(tree, b"In", PIECE_TITLE);
    assert_eq!(place(&w, &mut view, b"Answer").as_ref(), b"/Shop/needs/19");
    assert_eq!(place(&w, &mut view, PIECE_TITLE).as_ref(), b"/work/9");
    assert_eq!(w.root.pages().tasks().unwrap().rows(), Some(rows.as_slice()));
    assert_eq!(w.root.pages().tasks().unwrap().summary(), Some(&counts));

    // A minute uses the receipt clock even when the local wall clock jumps.
    w.env.now = Time::from_nanos(MINUTE);
    w.env.wall = Wall::EPOCH;
    d::fire(&mut w.root, &w.env, &mut Queue::uncapped());
    fact(f::browser_page_view(&w.root).tree(), b"State", "Waiting on you · 19 min since 22:11".as_bytes());
    let out = w.press(&mut view, Role::Link, b"Answer");
    assert_eq!(
        shown_address(&out),
        Address::InboxDetail {
            filter: Filter { project: Some(f::PROJECT), ..Filter::ALL },
            detail: InboxDetail::Need(NeedKey::Task { task: NUMBER, at: None }),
        }
    );
    w.step(d::Event::Returned { place: d::Place::Address(list_address) });
    assert_eq!(w.root.pages().tasks().unwrap().rows(), Some(rows.as_slice()));
    assert_eq!(w.root.pages().tasks().unwrap().summary(), Some(&counts));
}

fn names(w: &mut World, opening: &Queue<Request>) {
    let read = take_read(opening, &c::Read::Project { project: f::PROJECT });
    let limits = w.env.limits.client;
    let link = jig_client_protocol_link::Limits::new(limits.domain, limits.exchanges).unwrap();
    let mut project =
        jig_client_protocol_link::translate::documents::project(jig_client_test_records::owner_project_record(), &link)
            .unwrap();
    project.number = f::PROJECT;
    project.members = List::from_boxed(Box::new([c::ProjectMember {
        party: ANSWERER,
        name: text(b"Mara"),
        login: text(b"mara-login"),
        kind: c::PartyKind::Person,
        role: c::HeldRole::Member,
    }]));
    w.answer(read, c::ReadResult::Value(c::ReadValue::Project(Box::new(project))));
}

fn no_answer_act(tree: &Tree) {
    assert!(!has_style(tree, look::TASKS_KIND_OPEN));
    assert!(!has_style(tree, look::TASKS_WAITING));
    assert!(f::find(tree, Role::Link, b"Answer").is_none());
    assert!(!contains(tree, b"Why you"));
}

#[test]
fn another_party_and_a_role_use_only_names_and_open_needs_already_held() {
    let limits = f::domain_limits();
    let (root, _, _, rail) = f::root_at_with_needs(Address::Accounts, &limits);
    let env = skein_lib::Env { now: Time::ZERO, wall: ENDED, limits };
    let mut w = World { root, env };
    let opening = w.go(tasks_address(Some(NUMBER)));
    names(&mut w, &opening);
    let watch = detail_watch(&opening);
    for (address, state) in [
        (c::PersonAddress::Party(ANSWERER), "Waiting on Mara · 18 min since 22:11"),
        (c::PersonAddress::Party(ANSWERER + 1), "Waiting on person 87 · 18 min since 22:11"),
        (c::PersonAddress::Role(3), "Waiting · 18 min since 22:11"),
    ] {
        w.deliver(watch, c::Delivery::Task(Box::new(person(address, b"The release choice"))));
        let view = f::browser_page_view(&w.root);
        fact(view.tree(), b"State", state.as_bytes());
        no_answer_act(view.tree());
    }
    let need = client_documents::entry(c::ObjectKey::PersonTask(NUMBER), f::PROJECT, 1, ASKED, None);
    let mut inbox =
        client_documents::inbox(List::from_boxed(Box::new([need])), 1, c::Count { value: 0, limited: false }, 0, false);
    inbox.party = f::chat::PARTY;
    w.deliver(rail, c::Delivery::Inbox(Box::new(inbox)));
    let mut view = f::browser_page_view(&w.root);
    fact(view.tree(), b"State", "Waiting on you · 18 min since 22:11".as_bytes());
    assert!(contains(view.tree(), "person task · Task 19".as_bytes()));
    assert_eq!(place(&w, &mut view, b"Answer").as_ref(), b"/Shop/needs/19");
}

fn result(task: &c::Task, chosen_by: Option<u64>, value: c::ResultValue) -> c::Result {
    c::Result {
        raised: c::Text::empty(),
        task: task.chip.clone(),
        ending: c::Ending::Done,
        value: Some(value),
        at: Some(ENDED),
        acts: List::with_capacity(0),
        details: Some(Box::new(c::ResultDetails {
            chosen_by,
            contract: task.result_contract.clone(),
            requester: task.requester,
            executor: task.chip.details.details.executor,
            delegates: List::with_capacity(0),
            followups: None,
            proposal: None,
            cut: false,
        })),
    }
}

#[test]
fn answer_attribution_and_the_pressed_choice_follow_the_completed_result() {
    for (chosen_by, answered, label) in [
        (Some(f::chat::PARTY), "Answered by you · 22:29", b"Your answer".as_slice()),
        (Some(ANSWERER), "Answered by Mara · 22:29", b"The answer"),
        (Some(ANSWERER + 1), "Answered by person 87 · 22:29", b"The answer"),
        (None, "Answered · 22:29", b"The answer"),
    ] {
        let limits = f::domain_limits();
        let (root, _, _) = f::root_at(Address::Accounts, &limits);
        let env = skein_lib::Env { now: Time::ZERO, wall: ENDED, limits };
        let mut w = World { root, env };
        let opening = w.go(tasks_address(Some(NUMBER)));
        names(&mut w, &opening);
        let watch = detail_watch(&opening);
        let mut task = person(c::PersonAddress::Party(f::chat::PARTY), ASK);
        f::task::phase(&mut task, c::ChipPhase::Ended);
        let full = c::ResultValue::Report(text(ANSWER));
        if chosen_by == Some(f::chat::PARTY) {
            let short = c::DocumentText { bytes: run::text(b"Wait for"), cut: true };
            task.result =
                Some(c::TaskResult::Document(Box::new(result(&task, chosen_by, c::ResultValue::Report(short)))));
            let field = c::TaskTextField::Result;
            let out = w.deliver(watch, c::Delivery::Task(Box::new(task)));
            let read = take_read(&out, &c::Read::TaskText { task: NUMBER, field, from: 0 });
            w.answer(read, text_chunk(NUMBER, field, ANSWER));
        } else {
            // A chip ending holds the value, not who answered. Fetch the metadata once.
            task.chip.details.details.ending = Some(c::ChipEnding::Done(full.clone()));
            let result = result(&task, chosen_by, full);
            let out = w.deliver(watch, c::Delivery::Task(Box::new(task.clone())));
            let read = take_read(&out, &c::Read::Result { task: NUMBER });
            w.answer(read, c::ReadResult::Value(c::ReadValue::Result(Box::new(result))));
            let out = w.deliver(watch, c::Delivery::Task(Box::new(task)));
            for request in &out {
                if let Some(Down::Read { what, .. }) = down(request) {
                    panic!("completed task repeated its read: {what:?}");
                }
            }
        }
        let browser = f::browser_page_view(&w.root);
        let tree = browser.tree();
        only_person_facts(tree);
        no_answer_act(tree);
        fact(tree, b"State", answered.as_bytes());
        let box_id = f::find(tree, Role::Region, label).expect("named box");
        let at = node_at(tree, box_id);
        assert!(tree.nodes()[at].styles.as_slice().contains(&look::TASKS_ANSWER));
        assert_eq!(f::node_text(tree, at).as_ref(), skein_lib::bytes::concat(&[label, b"22:29", ANSWER]).as_ref());
        let saw = f::find(tree, Role::Disclosure, b"What the agent saw").expect("shared saw disclosure");
        let saw = &tree.nodes()[node_at(tree, saw)];
        assert!(saw.styles.as_slice().contains(&look::ASK_SAW));
        assert!(!saw.states.as_slice().contains(&State::Expanded));
        let mut choices = 0_u32;
        for (at, node) in tree.nodes().iter().enumerate() {
            if node.role == Role::Item {
                let words = f::node_text(tree, at);
                if words.as_ref() == ANSWER || words.as_ref() == b"Ship nowrecommended" {
                    choices = choices.checked_add(1).expect("fixture choices fit");
                    assert_eq!(node.styles.as_slice().contains(&look::TASKS_OFFERED_CHOSEN), words.as_ref() == ANSWER);
                    assert_eq!(node.styles.as_slice().contains(&look::TASKS_OFFERED_REC), words.as_ref() != ANSWER);
                }
            }
        }
        assert_eq!(choices, 2);
        assert!(f::find(tree, Role::Button, ANSWER).is_none());
        said_in_order(
            tree,
            &[
                label,
                ANSWER,
                b"The staged release passed.",
                b"Nightly still uses the old ref.",
                b"It offered",
                b"Ship now",
                ANSWER,
            ],
        );
        let terminal = terminal_text(&f::page_view(&w.root));
        let mut from = 0;
        for words in [
            "question · Task 19".as_bytes(),
            QUESTION,
            answered.as_bytes(),
            b"Asked",
            label,
            ANSWER,
            b"The staged release passed.",
            b"What the agent saw",
            b"Nightly still uses the old ref.",
            b"It offered",
            b"Ship now",
            "✓ Wait for the key".as_bytes(),
        ] {
            let Some(at) = skein_lib::bytes::find_from(&terminal, words, from) else {
                panic!("missing {words:?} in {terminal:?}");
            };
            from = at.checked_add(words.len()).expect("terminal words fit");
        }
    }
}

#[test]
fn closed_questions_leave_out_the_answer_and_only_draw_parts_the_words_hold() {
    let mut w = World::new();
    let watch = detail_watch(&w.go(tasks_address(Some(NUMBER))));
    for (words, body, saw, choices) in [
        (b"Really?\nSaw: We agree.\nChoice: Yes".as_slice(), false, true, true),
        (b"Really?\nWhy not?\nChoice: Yes", true, false, true),
        (b"Really?\n\nWhy not?", true, false, false),
        (b"Really?", false, false, false),
    ] {
        let mut task = person(c::PersonAddress::Party(f::chat::PARTY), words);
        f::task::phase(&mut task, c::ChipPhase::Ended);
        task.chip.details.details.ended_at = Some(ENDED);
        task.chip.details.details.ending = Some(c::ChipEnding::Cancelled {
            reason: text(b"No answer"),
            result: None,
            by: c::Requester::Person(f::chat::PARTY),
            at: ENDED,
        });
        w.deliver(watch, c::Delivery::Task(Box::new(task)));
        let view = f::browser_page_view(&w.root);
        let tree = view.tree();
        fact(tree, b"State", "– closed at 22:29".as_bytes());
        no_answer_act(tree);
        assert!(!has_style(tree, look::TASKS_ANSWER));
        assert_eq!(contains(tree, b"Why not?"), body);
        assert_eq!(has_style(tree, look::ASK_SAW), saw);
        assert_eq!(has_style(tree, look::TASKS_OFFERED), choices);
        assert_eq!(has_style(tree, look::NEED_BODY), body || saw || choices);
    }
}
