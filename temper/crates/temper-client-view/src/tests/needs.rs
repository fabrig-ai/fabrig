//! Browser needs words, roles and acts (temper/docs/design/client/pages/README.md).
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary tests inspect semantic subtrees and actions"
)]
mod row_paging;
mod stock;
use super::{
    documents, fixtures as f,
    task::{ITS_OUTPUT, MERGE_JOB, MERGE_TITLE, go_to_task, last_child},
};

use crate::look;

use jig_client::contract as c;

use skein_lib::{Env, List, Queue, Time, Wall};

use skein_ui::{Act, Role, Shortcut};
use temper_client_protocol_wire::v1 as w;

use temper_client_domain::{
    self as d, Address, Event,
    address::{Filter, InboxDetail, NeedKey, TaskNeed},
    pages::{self, needs},
};

pub(super) use super::fixtures::needs::{
    QUESTION, approval_row, approvals, check_size, decided_fixture, deliver_asked, event, fixture, fixture_title,
    fixture_watched, held, kinds, kinds_read, limits, object, offers, person, proposal, settings_owned, size_cases,
    words,
};

#[test]
fn group_open_card_adds_findings_but_keeps_question_controls_and_terminal_words() {
    for project in [Some(f::groups::PROJECT), None] {
        let mut root = f::groups::at(
            &[f::groups::QUESTION],
            &f::groups::bugs(),
            &[],
            false,
            Address::Inbox { filter: Filter { project, ..Filter::ALL } },
        );
        let terminal = super::home::group_view(&root, false);
        open(&mut root, object(1));
        let mut view = super::home::group_view(&root, true);
        let tree = view.tree();
        assert!(has(&view, "3 bugs in temper · the oldest 1 d".as_bytes()));
        assert!(detail(&view).iter().any(|n| n.styles.as_slice().contains(&look::CHIP_HIGH)));
        let from = card_part(&view, look::NEED_FACT_WIDE);
        assert_eq!(
            f::nodes_text(from).as_ref(),
            if project.is_none() { "InShop › Triager".as_bytes() } else { b"InTriager" }
        );
        let task = from.iter().find(|n| n.role == Role::Link && n.name.as_deref() == Some(b"Triager")).unwrap();
        assert_eq!(task.name.as_deref(), Some(b"Triager".as_slice()));
        let rows = super::inbox::subtree(tree, super::inbox::styled(tree, look::FINDING_ROWS));
        assert_eq!(rows.iter().filter(|n| n.role == Role::Item).count(), 3);
        assert!(!rows.iter().any(|n| n.role == Role::Link || n.binding.is_some()));
        let position = |style| tree.nodes().iter().position(|n| n.styles.as_slice().contains(&style)).unwrap();
        assert!(position(look::FLOW_Q) < position(look::FINDING_ROWS));
        assert!(position(look::FINDING_ROWS) < position(look::ASK_CONTEXT));
        assert!(has(&view, b"None blocks a landing."));
        assert!(f::find(tree, Role::Disclosure, b"What the agent saw").is_some());
        assert!(f::find(tree, Role::TextArea, b"Or tell it something else").is_some());
        let choices = super::inbox::subtree(tree, super::inbox::styled(tree, look::ASK_CHOICES));
        let buttons: Vec<_> = choices.iter().filter(|n| n.role == Role::Button).collect();
        assert_eq!(buttons[0].name.as_deref(), Some(b"A goal for each".as_slice()));
        assert!(buttons[0].styles.as_slice().contains(&look::RECOMMENDED));
        let button = buttons[0].id;
        assert_eq!(
            crate::act(&mut view, button, Act::Press),
            Some(d::Action::Pages(pages::Act::Needs(needs::Act::Choose {
                object: object(1),
                words: b"A goal for each".as_slice().into(),
            })))
        );
        let text = f::main_text(terminal.tree());
        assert!(skein_lib::bytes::find(&text, b"Findings: 2/2 2/8 2/10").is_some());
        assert!(skein_lib::bytes::find(&text, "Group: bugs · in temper".as_bytes()).is_some());
        assert!(!terminal.tree().nodes().iter().any(|n| n.styles.as_slice().contains(&look::FINDING_ROWS)));
    }
}

#[test]
fn standing_person_group_draws_requester_title_rows_choices_and_terminal_question() {
    const WORDS: &str = "Start goals?\nFindings: 2/2 2/8\nGroup: bugs · in temper\nChoice: Backlog them\nChoice: A goal for each (recommended)";
    let rows = f::groups::bugs();
    let root = at_first(f::groups::standing_person(WORDS, &rows[..2]));
    let mut view = super::home::group_view(&root, true);
    let tree = view.tree();
    let from = card_part(&view, look::NEED_FACT_WIDE);
    assert_eq!(f::nodes_text(from).as_ref(), "InShop › Standing triager".as_bytes());
    assert!(has(&view, "2 bugs in temper · the oldest 1 d".as_bytes()));
    assert!(detail(&view).iter().any(|node| node.styles.as_slice().contains(&look::CHIP_HIGH)));
    let links: Vec<_> = from.iter().filter(|node| node.role == Role::Link).collect();
    assert!(from.iter().any(|node| node.role == Role::Link && node.name.as_deref() == Some(b"Shop".as_slice())));
    assert_eq!(links.len(), 2, "standing requester only, no goal or milestone");
    assert_eq!(links[1].name.as_deref(), Some(b"Standing triager".as_slice()));
    let requester = links[1].id;
    let findings = super::inbox::subtree(tree, super::inbox::styled(tree, look::FINDING_ROWS));
    assert_eq!(findings.iter().filter(|node| node.role == Role::Item).count(), 2);
    assert!(!findings.iter().any(|node| node.role == Role::Link || node.binding.is_some()));
    let text = f::nodes_text(findings);
    let first = skein_lib::bytes::find(&text, b"The model picker keeps a later choice").unwrap();
    let second = skein_lib::bytes::find(&text, b"A resolution ignores later files").unwrap();
    assert!(first < second);
    assert!(skein_lib::bytes::find(&text, "qa · 1 d".as_bytes()).is_some());
    assert!(skein_lib::bytes::find(&text, "review · 16 h".as_bytes()).is_some());
    assert!(f::find(tree, Role::TextArea, b"Or tell it something else").is_some());
    let choices = super::inbox::subtree(tree, super::inbox::styled(tree, look::ASK_CHOICES));
    let buttons: Vec<_> = choices.iter().filter(|node| node.role == Role::Button).collect();
    assert_eq!(buttons.len(), 2);
    assert_eq!(buttons[0].name.as_deref(), Some(b"A goal for each".as_slice()));
    assert!(buttons[0].styles.as_slice().contains(&look::RECOMMENDED));
    assert_eq!(buttons[1].name.as_deref(), Some(b"Backlog them".as_slice()));
    let choice = buttons[0].id;
    assert_eq!(
        crate::act(&mut view, requester, Act::Press),
        Some(d::Action::Pages(pages::Act::Go { address: Address::Task { task: 55 } }))
    );
    assert_eq!(
        crate::act(&mut view, choice, Act::Press),
        Some(d::Action::Pages(pages::Act::Needs(needs::Act::Choose {
            object: c::ObjectKey::PersonTask(f::INBOX_TASK),
            words: b"A goal for each".as_slice().into(),
        })))
    );
    let terminal = super::home::group_view(&root, false);
    let text = f::main_text(terminal.tree());
    assert!(skein_lib::bytes::find(&text, WORDS.as_bytes()).is_some(), "terminal keeps the question's written words");
    assert!(!terminal.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&look::FINDING_ROWS)));
}

fn deliver_decided(
    root: &mut d::Domain,
    watch: skein_lib::Token,
    kind: temper_protocol_reaches::Kind,
    words: Option<&[u8]>,
) {
    deliver_decision_rows(root, watch, &[decision_record(kind, words)]);
}

fn decision_record(kind: temper_protocol_reaches::Kind, words: Option<&[u8]>) -> w::Decision {
    let reach = temper_protocol_reaches::Reach {
        kind,
        class: temper_protocol_reaches::Class::Decide,
        reason: temper_protocol_reaches::Reason::Kind,
        under: if words.is_some() { 2 } else { 0 },
        sets: 0,
        matched: 0,
        dial: temper_protocol_reaches::Dial::AsSet,
        words: words.and_then(skein_lib::Name::from_checked),
    };
    w::Decision {
        goal: None,
        goal_title: None,
        number: 1,
        task: 99,
        at: 0,
        question: b"Which tests?".as_slice().into(),
        took: b"The focused suite".as_slice().into(),
        why: b"It covers the rule.".as_slice().into(),
        overturned: false,
        reach: temper_protocol_reaches::reach_record(&reach),
        facts: None,
        answered: None,
    }
}

fn deliver_decision_rows(root: &mut d::Domain, watch: skein_lib::Token, rows: &[w::Decision]) {
    use temper_client_protocol_wire as wire;
    let document = w::Decisions {
        project: f::PROJECT,
        rows: List::from_boxed(rows.into()),
        asked: List::with_capacity(0),
        cut: false,
    };
    let mut out = Queue::uncapped();
    event(
        root,
        Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::FamilyDelivered {
                    watch,
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::decisions(&document),
                    },
                    digest: [0; 32],
                },
            },
        },
        &mut out,
    );
}

fn root() -> d::Domain {
    fixture(QUESTION, false, 3, false, Filter { project: Some(f::PROJECT), ..Filter::ALL })
}

fn act(root: &mut d::Domain, act: needs::Act) {
    f::root_event(root, Event::Act { action: d::Action::Pages(pages::Act::Needs(act)) });
}

fn choose(root: &mut d::Domain, message: u64) {
    act(root, needs::Act::Choose { object: object(message), words: b"In the store".as_slice().into() });
}

fn main(view: &crate::View) -> &[skein_ui::Node] {
    let nodes = view.tree().nodes();
    let i = nodes.iter().position(|n| n.role == Role::Main).unwrap();
    &nodes[i..i.checked_add(usize::try_from(nodes[i].size).unwrap()).unwrap()]
}

fn styled(view: &crate::View, style: skein_ui::Style) -> &skein_ui::Node {
    main(view).iter().find(|n| n.styles.as_slice().contains(&style)).expect("styled part")
}

fn press(view: &mut crate::View, name: &[u8]) -> d::Action {
    let node = f::find(view.tree(), Role::Button, name).expect("button");
    crate::act(view, node, Act::Press).unwrap()
}

fn expected(act: needs::Act) -> d::Action {
    d::Action::Pages(pages::Act::Needs(act))
}

fn has(view: &crate::View, words: &[u8]) -> bool {
    skein_lib::bytes::find(&f::main_text(view.tree()), words).is_some()
}

fn open_card(root: &d::Domain) -> &pages::inbox::Card {
    let needs::Need::Card(card) =
        root.pages().needs().shown(root.pages().inbox().unwrap(), root.forge().approvals()).unwrap()
    else {
        panic!("inbox card")
    };
    card
}

fn home_card(root: &d::Domain, words: &crate::words::Words) -> (skein_ui::Tree, crate::frame::Bindings) {
    let limits = f::tree_limits();
    let mut builder = skein_ui::Builder::new(&limits);
    let mut bindings = crate::frame::Bindings::new(limits.bindings);
    crate::pages::home_cards::cards(
        &mut builder,
        root,
        &[needs::Need::Card(open_card(root))],
        false,
        words,
        &mut bindings,
        &mut crate::words::Times::new(f::NOW),
    );
    (builder.finish(), bindings)
}

fn home_parts(root: &d::Domain, object: c::ObjectKey) {
    assert_eq!(crate::pages::ask::card_kind(open_card(root)), crate::words::Word::HomeQuestion);
    let (home, bindings) = home_card(root, &f::browser_words());
    let text = f::text(&home);
    for words in [b"MakeProject answers".as_slice(), b"The box test reproduces"] {
        assert!(skein_lib::bytes::find(&text, words).is_none());
    }
    for name in ["In jig’s store".as_bytes(), b"In temper serve"] {
        assert!(f::find(&home, Role::Button, name).is_some());
    }
    assert!(f::find(&home, Role::Link, b"Tell it something else").is_some());
    let choice = home
        .nodes()
        .iter()
        .find(|node| node.role == Role::Button && node.name.as_deref() == Some("In jig’s store".as_bytes()))
        .unwrap();
    assert_eq!(
        bindings.decode(choice.binding.unwrap().token, Act::Press),
        Some(expected(needs::Act::Choose { object, words: "In jig’s store".as_bytes().into() }))
    );
}

#[test]
fn example_parts_are_in_order_and_choices_keep_their_names_and_acts() {
    for (mut root, object, title, task, _) in [
        (Box::new(root()), object(1), b"welcome-stall".as_slice(), f::INBOX_TASK, true),
        (
            Box::new(word_person(QUESTION, false, false, c::Requester::Task(42))),
            c::ObjectKey::PersonTask(f::INBOX_TASK),
            b"Task 42",
            42,
            true,
        ),
        (Box::new(finished_person(true)), c::ObjectKey::PersonTask(f::INBOX_TASK), b"Task 42", 42, true),
        (
            Box::new(word_person(QUESTION, false, true, c::Requester::Person(73))),
            c::ObjectKey::PersonTask(f::INBOX_TASK),
            "Fix the dropped watch in jig’s store, or keep it alive in temper serve?".as_bytes(),
            f::INBOX_TASK,
            false,
        ),
    ] {
        let needs::Need::Card(card) =
            root.pages().needs().shown(root.pages().inbox().unwrap(), root.forge().approvals()).unwrap()
        else {
            panic!("inbox card")
        };
        if card.whole.is_some() {
            assert_eq!(
                crate::pages::ask::read(card, &f::words(), c::Budgets::On).short.as_ref(),
                b"Fix the dropped watch"
            );
        }
        open(&mut root, object);
        let mut view = f::browser_page_view(&root);
        let styles = [
            look::WORK_KICKER,
            look::NEED_KIND,
            look::FLOW_Q,
            look::TASKS_DETAIL_FACTS,
            look::ASK_CONTEXT,
            look::ASK_SAW,
            look::ASK_CHOICES,
            look::NEED_TELL,
        ];
        let order: Vec<_> =
            styles.iter().map(|s| main(&view).iter().position(|n| n.styles.as_slice().contains(s)).unwrap()).collect();
        assert!(order.windows(2).all(|p| p[0] < p[1]));
        {
            assert_eq!(styled(&view, look::FLOW_Q).role, Role::Heading { level: 1 });
            assert_eq!(
                styled(&view, look::FLOW_Q).name.as_deref(),
                Some("Fix the dropped watch in jig’s store, or keep it alive in temper serve?".as_bytes())
            );
        }
        let title = f::find(view.tree(), Role::Link, title).unwrap();
        assert_eq!(
            crate::act(&mut view, title, Act::Press),
            Some(d::Action::Pages(pages::Act::Go { address: Address::Task { task } }))
        );
        assert_eq!(styled(&view, look::ASK_SAW).role, Role::Disclosure);
        assert_eq!(styled(&view, look::ASK_SAW).name.as_deref(), Some(b"What the agent saw".as_slice()));
        assert!(!styled(&view, look::ASK_SAW).states.as_slice().contains(&skein_ui::State::Expanded));
        assert_eq!(styled(&view, look::REC).role, Role::Text);
        assert_eq!(styled(&view, look::REC).name.as_deref(), Some(b"recommended".as_slice()));
        assert_eq!(styled(&view, look::RECOMMENDED).name.as_deref(), Some("In jig’s store".as_bytes()));
        let choice = styled(&view, look::RECOMMENDED);
        let start = main(&view).iter().position(|n| n.id == choice.id).unwrap();
        let end = start.checked_add(usize::try_from(choice.size).unwrap()).unwrap();
        assert!(
            !main(&view)[start..end]
                .iter()
                .any(|n| n.text.iter().any(|run| run.text.as_ref() == "In jig’s store".as_bytes()))
        );
        assert_eq!(
            press(&mut view, "In jig’s store".as_bytes()),
            expected(needs::Act::Choose { object, words: "In jig’s store".as_bytes().into() })
        );
        assert_eq!(
            press(&mut view, b"In temper serve"),
            expected(needs::Act::Choose { object, words: b"In temper serve".as_slice().into() })
        );
        for name in ["Reply…".as_bytes(), b"Later"] {
            assert!(f::find(view.tree(), Role::Button, name).is_none());
        }
        assert!(f::find(view.tree(), Role::TextArea, b"Or tell it something else").is_some());
        home_parts(&root, object);
    }
}

#[test]
fn first_choice_is_primary_when_none_recommends_and_only_recommendations_have_rec() {
    use temper_protocol_reaches::{Class, Kind, Reach, Reason};
    for (words, primary, rec) in [
        ("Where?\nChoice: First\nChoice: Second", b"First".as_slice(), false),
        ("Where?\nChoice: First\nChoice: Second (recommended)", b"Second".as_slice(), true),
    ] {
        let root = at_first(fixture(words, false, 1, false, Filter::ALL));
        let view = f::browser_page_view(&root);
        assert_eq!(styled(&view, look::RECOMMENDED).name.as_deref(), Some(primary));
        assert_eq!(main(&view).iter().any(|n| n.styles.as_slice().contains(&look::REC)), rec);
    }
    let base = Reach {
        kind: Kind::Implementation,
        class: Class::Ask,
        reason: Reason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: temper_protocol_reaches::Dial::AsSet,
        words: None,
    };
    let mut cases = Vec::new();
    for (kind, clause) in [
        (Kind::Wording, "it is a wording choice"),
        (Kind::Retry, "it retries or splits a failing task"),
        (Kind::Implementation, "it is an implementation choice"),
        (Kind::Tests, "it changes only tests"),
        (Kind::Dependency, "it adds a dependency"),
        (Kind::Departure, "it departs from a landed design"),
        (Kind::Money, "it spends money past a budget"),
        (Kind::Irreversible, "it can’t be undone"),
        (Kind::Rules, "it changes what reaches you"),
        (Kind::Other, "no kind of decision names it"),
    ] {
        for (class, words) in [
            (Class::Ask, "asks you unless your dial is hands-off"),
            (Class::MustAsk, "asks you, whatever your dial"),
            (Class::Wait, "always waits for you"),
        ] {
            let mut expected = String::from("Reached you because ");
            expected.push_str(clause);
            expected.push_str(", which ");
            expected.push_str(words);
            expected.push('.');
            cases.push((Reach { kind, class, ..base }, true, expected));
        }
    }
    cases.extend([
        (
            Reach {
                reason: Reason::Set {
                    number: 1,
                    name: skein_lib::Name::new(b"budgets", skein_lib::Grammar::LowercaseDigitsHyphen),
                },
                ..base
            },
            true,
            "Reached you because it changes budgets, which asks you unless your dial is hands-off.".into(),
        ),
        (
            Reach { reason: Reason::Set { number: 1, name: None }, ..base },
            false,
            "Reached you because it changes one of Shop’s path sets, which asks you unless your dial is hands-off.".into(),
        ),
        (
            Reach { under: 2, words: skein_lib::Name::from_checked(b"fixes that keep the wire format"), ..base },
            true,
            "Reached you because it is an implementation choice under “fixes that keep the wire format”, which asks you unless your dial is hands-off.".into(),
        ),
        (Reach { reason: Reason::Always, ..base }, true, "Reached you because its goal always asks you.".into()),
    ]);
    for (reach, read, expected) in cases {
        let filter = if read { Filter { project: Some(f::PROJECT), ..Filter::ALL } } else { Filter::ALL };
        let (mut root, _, watch) = fixture_watched(QUESTION, false, 1, false, filter, None);
        deliver_asked(&mut root, watch, Some(reach));
        open_first(&mut root);
        let view = f::browser_page_view(&root);
        let fact = expected.strip_prefix("Reached you because ").unwrap().strip_suffix('.').unwrap();
        assert!(has(&view, fact.as_bytes()), "{reach:?}: missing {fact}");
        let (home, _) = home_card(&root, &f::browser_words());
        assert!(f::find(&home, Role::Paragraph, expected.as_bytes()).is_some());
    }
}

#[test]
fn tell_with_choices_folds_as_the_last_choice_and_reopens_with_an_undone_draft() {
    const SUMMARY: &[u8] = b"Tell it something else";
    const FIELD: &[u8] = b"Or tell it something else";
    const DRAFT: &[u8] = b"Try both first";
    let mut root = at_first(root());
    let object = object(1);
    open(&mut root, object);
    let mut view = f::browser_page_view(&root);
    let tree = view.tree();
    let choices = super::inbox::subtree(tree, super::inbox::styled(tree, look::ASK_CHOICES));
    let after_first = 1 + usize::try_from(choices[1].size).unwrap();
    let after_second = after_first + usize::try_from(choices[after_first].size).unwrap();
    assert_eq!(choices[1].role, Role::Button);
    assert_eq!(choices[after_first].role, Role::Button);
    let fold = &choices[after_second];
    assert_eq!(fold.role, Role::Disclosure);
    assert_eq!(fold.name.as_deref(), Some(SUMMARY));
    assert!(!fold.states.as_slice().contains(&skein_ui::State::Expanded));
    assert_eq!(after_second + usize::try_from(fold.size).unwrap(), choices.len());
    let field = f::find(tree, Role::TextArea, FIELD).unwrap();
    assert_eq!(choices[after_second + 1].id, field);
    assert_eq!(main(&view).iter().filter(|n| n.role == Role::TextArea).count(), 1);

    let action = crate::act(&mut view, field, Act::Input { value: DRAFT.into() }).unwrap();
    f::root_event(&mut root, Event::Act { action });
    let mut view = f::browser_page_view(&root);
    let tree = view.tree();
    let fold = super::inbox::subtree(tree, super::inbox::styled(tree, look::NEED_TELL));
    assert!(fold[0].states.as_slice().contains(&skein_ui::State::Expanded));
    assert!(fold.iter().any(|n| n.role == Role::Button && n.name.as_deref() == Some(b"Send")));
    let action = press(&mut view, b"Send");
    f::root_event(&mut root, Event::Act { action });
    act(&mut root, needs::Act::Undo { subject: needs::Subject::Object(object) });
    open(&mut root, object);

    assert!(!root.pages().needs().replying(object), "Undo restored words without opening a reply session");
    let view = f::browser_page_view(&root);
    assert!(styled(&view, look::NEED_TELL).states.as_slice().contains(&skein_ui::State::Expanded));
    let field = f::find(view.tree(), Role::TextArea, FIELD).unwrap();
    assert_eq!(view.tree().find(field).unwrap().value.as_ref().unwrap().text.as_ref(), DRAFT);
}

#[test]
fn tell_field_keeps_words_and_sends_only_a_nonblank_reply() {
    for (words, send) in
        [("", false), ("  ", false), ("My reply", true), ("A reply longer than the ordinary card text bound.", true)]
    {
        let mut root = at_first(root());
        let mut view = f::browser_page_view(&root);
        let field = f::find(view.tree(), Role::TextArea, b"Or tell it something else").unwrap();
        let input = crate::act(&mut view, field, Act::Input { value: words.as_bytes().into() }).unwrap();
        assert_eq!(
            input,
            d::Action::Pages(pages::Act::CardWords { object: object(1), words: words.as_bytes().into() })
        );
        event(&mut root, Event::Act { action: input }, &mut Queue::uncapped());
        let mut view = f::browser_page_view(&root);
        assert_eq!(styled(&view, look::NEED_TELL).role, Role::Disclosure);
        assert!(styled(&view, look::NEED_TELL).states.as_slice().contains(&skein_ui::State::Expanded));
        let field = f::find(view.tree(), Role::TextArea, b"Or tell it something else").unwrap();
        let node = view.tree().find(field).unwrap();
        assert_eq!(node.placeholder.as_deref(), Some(b"Or tell it something else".as_slice()));
        assert!(node.focus.is_none());
        assert_eq!(node.value.as_ref().unwrap().text.as_ref(), words.as_bytes());
        assert_eq!(f::find(view.tree(), Role::Button, b"Send").is_some(), send);
        assert!(f::find(view.tree(), Role::Button, b"Cancel").is_none());
        if send {
            let action = press(&mut view, b"Send");
            assert_eq!(action, expected(needs::Act::SendReply { object: object(1) }));
            let mut out = Queue::uncapped();
            event(&mut root, Event::Act { action }, &mut out);
            let lines = root.pages().needs().answered(f::NOW, needs::ANSWERED_ON_NEEDS, None);
            assert_eq!(lines[0].label, needs::Label::Reply(words.as_bytes().into()));
            assert_eq!(lines[0].subject, needs::Subject::Object(object(1)));
            assert_eq!(requested(&out), [(need_address(filter(&root), question_key(2)), true)]);
        }
    }
}

#[test]
fn plain_and_cut_words_have_no_choices_or_saw() {
    for (words, cut) in [
        ("A plain question?\n\nSome context.", false),
        ("A plain question?\nA second line.\n\nSome context.", false),
        (QUESTION, true),
    ] {
        for (mut root, short) in [
            (Box::new(fixture(words, cut, 1, false, Filter::ALL)), cut),
            (Box::new(word_person(words, cut, false, c::Requester::Task(42))), false),
            (
                Box::new(word_person_read(
                    words,
                    cut,
                    false,
                    c::Requester::Task(42),
                    Some(c::ReadResult::None(c::ReadNone::Busy)),
                )),
                cut,
            ),
        ] {
            open_first(&mut root);
            let view = f::browser_page_view(&root);
            assert!(
                !main(&view).iter().any(|n| n.styles.as_slice().contains(&look::ASK_CHOICES)
                    || n.styles.as_slice().contains(&look::ASK_SAW))
            );
            assert!(f::find(view.tree(), Role::TextArea, b"Or tell it something else").is_some());
            assert_eq!(styled(&view, look::NEED_TELL).role, Role::Slot);
            assert!(has(&view, b"Some context.") || has(&view, b"Choice:"));
            let card = root.pages().inbox().unwrap().cards.get(0).unwrap();
            let message = card.group == c::InboxGroup::Questions;
            assert_eq!(
                crate::pages::ask::read(card, &f::words(), c::Budgets::On).short.as_ref(),
                words.lines().next().unwrap().as_bytes()
            );
            assert_eq!(has(&view, b"This question is cut here."), short);
            if short {
                let mut view = view;
                let link = f::find(view.tree(), Role::Link, b"Read the rest").unwrap();
                assert_eq!(
                    crate::act(&mut view, link, Act::Press),
                    Some(d::Action::Pages(pages::Act::Go {
                        address: Address::Task { task: if message { f::INBOX_TASK } else { 42 } }
                    }))
                );
            } else if cut {
                assert!(has(&view, "…".as_bytes()));
            }
        }
    }
}

pub(super) fn milestone_task(change: bool) -> c::Task {
    let mut task = f::task::document();
    task.chip.task = f::INBOX_TASK;
    task.chip.title = words(if change { "Keep task history" } else { "S7 history in task logs" });
    let mut milestone = task.chip.clone();
    milestone.task = 700;
    milestone.title = words("Store shape");
    milestone.details.details.executor =
        c::Executor::Procedure { connector: jig_client::shapes::RECURRING, code: jig_client::shapes::GATHERING };
    task.lineage_chips = List::uncapped();
    task.lineage_chips.push(milestone).unwrap();
    task.requester = c::Requester::Task(700);
    if change {
        let mut goal = task.chip.clone();
        goal.task = 701;
        goal.title = words("S7 history in task logs");
        task.lineage_chips.push(goal).unwrap();
        task.requester = c::Requester::Task(701);
    }
    task
}

#[test]
fn from_line_names_the_milestone_goal_and_change_with_task_links() {
    for change in [false, true] {
        let task = milestone_task(change);
        let root = at_first(f::needs::with_task(task, Filter::ALL));
        let mut view = f::browser_page_view(&root);
        let expected = if change {
            "InShop › Store shape › S7 history in task logs › Keep task history"
        } else {
            "InShop › Store shape › S7 history in task logs"
        };
        assert_eq!(f::nodes_text(card_part(&view, look::NEED_FACT_WIDE)).as_ref(), expected.as_bytes());
        let link = f::find(view.tree(), Role::Link, b"Store shape").unwrap();
        assert_eq!(
            crate::act(&mut view, link, Act::Press),
            Some(d::Action::Pages(pages::Act::Go { address: Address::Task { task: 700 } }))
        );
        let goal = f::find(view.tree(), Role::Link, b"S7 history in task logs").unwrap();
        assert_eq!(
            crate::act(&mut view, goal, Act::Press),
            Some(d::Action::Pages(pages::Act::Go {
                address: Address::Task { task: if change { 701 } else { f::INBOX_TASK } }
            }))
        );
        let terminal = f::page_view(&root);
        assert!(skein_lib::bytes::find(&f::main_text(terminal.tree()), "Store shape › ".as_bytes()).is_some());
    }
}

#[test]
fn opened_card_and_later_order() {
    let (mut root, _, decided) =
        fixture_watched(QUESTION, false, 3, false, Filter { project: Some(f::PROJECT), ..Filter::ALL }, None);
    deliver_decided(&mut root, decided, temper_protocol_reaches::Kind::Tests, None);
    let view = f::browser_page_view(&root);
    assert!(!has(&view, b"Next:"));
    open(&mut root, object(3));
    assert!(has(&f::browser_page_view(&root), b"third"));
    let view = f::browser_page_view(&root);
    assert_eq!(styled(&view, look::NEED_KIND).name.as_deref(), Some("question · Task 9".as_bytes()));
    act(&mut root, needs::Act::Later { object: object(3) });
    let list = Address::Inbox { filter: filter(&root) };
    went(&mut root, list);
    choose(&mut root, 1);
    choose(&mut root, 2);
    let view = f::browser_page_view(&root);
    assert!(!has(&view, b"The last one"));
    assert!(root.pages().needs().later(object(3)));
    assert!(has(&view, "Decided for you · 1".as_bytes()));
    assert!(!has(&view, b"for 24 hours, then in each task's history"));
    assert!(f::find(view.tree(), Role::Link, b"What reaches you").is_some());
    let nodes = main(&view);
    let answered = nodes
        .iter()
        .position(|node| node.role == Role::Region && node.name.as_deref() == Some("Answered · 2".as_bytes()))
        .unwrap();
    let decided = nodes
        .iter()
        .position(|node| node.role == Role::Region && node.name.as_deref() == Some("Decided for you · 1".as_bytes()))
        .unwrap();
    assert!(answered < decided);
}

#[test]
fn answered_lines_have_titles_labels_and_undo_only_during_hold() {
    for (reply, label) in [(false, "In the store"), (true, "Replied: “My words”")] {
        let mut root = root();
        if reply {
            act(&mut root, needs::Act::OpenReply { object: object(1) });
            f::root_event(
                &mut root,
                Event::Act {
                    action: d::Action::Pages(pages::Act::CardWords {
                        object: object(1),
                        words: b"My words".as_slice().into(),
                    }),
                },
            );
            act(&mut root, needs::Act::SendReply { object: object(1) });
        } else {
            choose(&mut root, 1);
        }
        let mut view = f::browser_page_view(&root);
        assert!(has(&view, b"Answered"));
        assert!(has(&view, b"welcome-stall"));
        assert!(has(&view, label.as_bytes()));
        let line = styled_nodes(&view, look::DECISION_ROW);
        assert!(line.iter().all(|n| n.role != Role::Link));
        assert!(main(&view).iter().any(|n| n.role == Role::Button && n.name.as_deref() == Some(b"Undo")));
        assert_eq!(
            press(&mut view, b"Undo"),
            expected(needs::Act::Undo { subject: needs::Subject::Object(object(1)) })
        );
        d::fire(
            &mut root,
            &Env { now: Time::ZERO.saturating_add(needs::HOLD), wall: f::NOW, limits: f::domain_limits() },
            &mut Queue::uncapped(),
        );
        let view = f::browser_page_view(&root);
        assert!(has(&view, label.as_bytes()));
        assert!(f::find(view.tree(), Role::Button, b"Undo").is_none());
    }
}

#[test]
fn finding_backlog_has_a_plain_title_and_undo_while_held() {
    use pages::findings::{Act as F, Id};
    let rows = f::groups::bugs();
    let [row, ..] = rows.as_ref() else { panic!("finding fixture") };
    let id = Id { project: f::groups::PROJECT, number: row.number };
    let title = row.title.as_ref();
    let mut root = f::groups::fixture(&[], &[], &rows[..1], false);
    let backlog = d::Action::Pages(pages::Act::Finding(F::Backlog { id }));
    let undo = expected(needs::Act::Undo { subject: needs::Subject::Finding(id) });
    let mut env = Env { now: Time::ZERO, wall: f::groups::NOW, limits: f::domain_limits() };
    let mut out = Queue::uncapped();
    for undone in [true, false] {
        let address = need_address(filter(&root), NeedKey::Finding(id));
        went(&mut root, address);
        let mut view = f::browser_page_view(&root);
        let action = press(&mut view, b"Backlog");
        assert_eq!(action, backlog);
        d::step(&mut root, &env, Event::Act { action }, &mut out);
        let list = Address::Inbox { filter: filter(&root) };
        assert_eq!(requested(&out), [(list.clone(), true)]);
        out.clear();
        went(&mut root, list.clone());

        let mut view = f::browser_page_view(&root);
        assert!(f::find(view.tree(), Role::Heading { level: 1 }, b"Nothing needs you.").is_some());
        let tree = view.tree();
        let toast = super::inbox::subtree(tree, super::inbox::styled(tree, look::TOAST));
        assert_eq!(f::nodes_text(toast).as_ref(), b"Answered: Backlog");
        let line = super::inbox::subtree(tree, super::inbox::styled(tree, look::DECISION_ROW));
        assert!(
            skein_lib::bytes::find(&f::nodes_text(line), "The model picker keeps a later choiceBacklog✓".as_bytes())
                .is_some()
        );
        assert!(f::find(tree, Role::Link, title).is_none());
        let button =
            line.iter().find(|node| node.role == Role::Button && node.name.as_deref() == Some(b"Undo")).unwrap().id;
        let action = crate::act(&mut view, button, Act::Press).unwrap();
        assert_eq!(action, undo);
        if undone {
            d::step(&mut root, &env, Event::Act { action }, &mut out);
            assert!(out.is_empty());
            let view = f::browser_page_view(&root);
            assert_eq!(root.pages().address(), &list);
            assert!(f::find(view.tree(), Role::Link, title).is_some());
            assert!(!view.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&look::TOAST)));
            assert!(f::find(view.tree(), Role::Button, b"Undo").is_none());
        }
    }
    env.now = env.now.saturating_add(needs::HOLD);
    d::fire(&mut root, &env, &mut out);
    let _attempt = f::goal::sent_attempt(out);
    let view = f::browser_page_view(&root);
    let tree = view.tree();
    let line = super::inbox::subtree(tree, super::inbox::styled(tree, look::DECISION_ROW));
    assert!(
        skein_lib::bytes::find(&f::nodes_text(line), "The model picker keeps a later choiceBacklog✓".as_bytes())
            .is_some()
    );
    assert!(f::find(tree, Role::Link, title).is_none());
    assert!(f::find(tree, Role::Button, b"Undo").is_none());
    assert!(f::find(tree, Role::Button, b"Backlog").is_none());
}

#[test]
fn done_with_and_without_lines_and_home_project() {
    for (answered, decided_rows) in [(false, false), (true, false), (false, true), (true, true)] {
        let (mut root, _, decided) = fixture_watched(QUESTION, false, u32::from(answered), false, Filter::ALL, None);
        if decided_rows {
            deliver_decided(&mut root, decided, temper_protocol_reaches::Kind::Tests, None);
        }
        if answered {
            choose(&mut root, 1);
        }
        let mut view = f::browser_page_view(&root);
        assert!(
            f::find(
                view.tree(),
                Role::Heading { level: 1 },
                if decided_rows { b"Nothing needs you. One was decided for you." } else { b"Nothing needs you." }
            )
            .is_some()
        );
        assert!(has(&view, b"Every question is answered. Work carries on; Home tells you what changed."));
        assert_eq!(
            main(&view).iter().any(|n| n.styles.as_slice().contains(&look::DECISION_QUESTION)
                && n.name.as_deref() == Some(b"welcome-stall")),
            answered
        );
        assert_eq!(has(&view, "Decided for you · 1".as_bytes()), decided_rows);
        if decided_rows {
            assert!(f::find(view.tree(), Role::Link, b"Which tests?").is_some());
            assert!(f::find(view.tree(), Role::Link, b"Limits").is_none());
            let nodes = main(&view);
            let region = nodes
                .iter()
                .position(|node| {
                    node.role == Role::Region && node.name.as_deref() == Some("Decided for you · 1".as_bytes())
                })
                .unwrap();
            let home =
                nodes.iter().position(|node| node.role == Role::Link && node.name.as_deref() == Some(b"Home")).unwrap();
            assert!(region > home);
        }
        assert_list(&view);
        let home = main(&view).iter().find(|n| n.role == Role::Link && n.name.as_deref() == Some(b"Home")).unwrap().id;
        assert_eq!(
            crate::act(&mut view, home, Act::Press),
            Some(d::Action::Pages(pages::Act::Go { address: Address::AllHome }))
        );
    }
}

#[test]
fn a_decision_detail_and_terminal_draw_the_recorded_rule() {
    use temper_protocol_reaches::Kind;
    for (kind, words, expected) in [
        (Kind::Findings, Some(b"routine repairs after landing".as_slice()), "routine repairs after landing."),
        (Kind::Findings, None, "starting work on findings."),
        (Kind::Tests, Some(b"snapshots only".as_slice()), "test-only changes under “snapshots only”."),
    ] {
        let filter = Filter::ALL;
        let (mut root, _, watch) = fixture_watched(QUESTION, false, 0, false, filter, None);
        deliver_decided(&mut root, watch, kind, words);
        let terminal = f::page_view(&root);
        assert!(has(&terminal, &skein_lib::bytes::concat(&[b"Allowed: ", expected.as_bytes()])));
        let address =
            Address::InboxDetail { filter, detail: InboxDetail::Decided { project: Some(f::PROJECT), number: 1 } };
        f::root_event(&mut root, Event::Went { place: d::Place::Address(address) });
        let detail = f::browser_page_view(&root);
        let allowed =
            super::inbox::subtree(detail.tree(), super::inbox::styled(detail.tree(), look::DECISION_FACT_WIDE));
        assert_eq!(
            f::nodes_text(allowed).as_ref(),
            skein_lib::bytes::concat(&[b"Allowed", expected.as_bytes()]).as_ref()
        );
    }
}

#[test]
fn browser_decision_rows_link_the_full_question_with_time_choice_and_status() {
    const QUESTION_TEXT: &[u8] = b"Which tests should be run before we check the rest of the narrow paths?";
    let filter = Filter { project: Some(f::PROJECT), kind: Some(d::address::Kind::Question), goal: None };
    let (mut root, _, watch) = fixture_watched(QUESTION, false, 0, false, filter, None);
    for (done, overturned, expected) in
        [(false, false, b"".as_slice()), (true, false, "✓ landed".as_bytes()), (true, true, b"overturned".as_slice())]
    {
        let mut row = decision_record(temper_protocol_reaches::Kind::Tests, None);
        row.at = 12 * 60_000_000_000;
        row.question = QUESTION_TEXT.into();
        row.facts = Some(w::DecidedTask {
            title: b"A named asker".as_slice().into(),
            milestone: None,
            ended: if done { Some(w::DecidedEnd { at: row.at, done: true }) } else { None },
        });
        row.overturned = overturned;
        deliver_decision_rows(&mut root, watch, &[row]);
        let mut view = f::browser_page_view(&root);
        let tree = view.tree();
        let nodes = super::inbox::subtree(tree, super::inbox::styled(tree, look::DECISION_ROW));
        assert_eq!(nodes[0].role, Role::Link);
        assert_eq!(nodes[0].name.as_deref(), Some(QUESTION_TEXT));
        assert_eq!(
            f::nodes_text(nodes).as_ref(),
            skein_lib::bytes::concat(&[b"00:12", QUESTION_TEXT, b"The focused suite", expected]).as_ref()
        );
        assert!(nodes.iter().all(|node| node.role != Role::Button));
        assert_eq!(
            nodes.iter().any(|node| node.styles.as_slice().contains(&look::DECISION_LANDED)),
            done && !overturned
        );
        let link = nodes[0].id;
        let detail = InboxDetail::Decided { project: None, number: 1 };
        assert_eq!(
            crate::act(&mut view, link, Act::Press),
            Some(d::Action::Pages(pages::Act::Go { address: Address::InboxDetail { filter, detail } }))
        );
        assert_eq!(
            crate::href(&mut view, link, root.pages().me(root.client())).as_deref(),
            Some(b"/Shop/needs/decided/1?kind=question".as_slice())
        );
    }
}

#[test]
fn decision_detail_opens_without_a_card_overlay_and_owns_overturn() {
    let filter = Filter::ALL;
    let (mut root, _, watch) = fixture_watched(QUESTION, false, 1, false, filter, None);
    let mut row = decision_record(temper_protocol_reaches::Kind::Tests, None);
    row.facts = Some(w::DecidedTask {
        title: b"A named asker".as_slice().into(),
        milestone: Some(w::ChangeFrom { task: 3, title: b"Milestone title".as_slice().into() }),
        ended: None,
    });
    row.goal = Some(47);
    row.goal_title = Some(b"Repair tests".as_slice().into());
    deliver_decision_rows(&mut root, watch, &[row.clone()]);
    let detail = InboxDetail::Decided { project: Some(f::PROJECT), number: row.number };
    f::root_event(&mut root, Event::Went { place: d::Place::Address(Address::InboxDetail { filter, detail }) });
    let mut view = f::browser_page_view(&root);
    assert!(f::find(view.tree(), Role::Heading { level: 1 }, &row.question).is_some());
    for words in [
        "decided for you · Task 99",
        "Took",
        "The focused suite",
        "Started",
        "Asked by",
        "Shop · Milestone title › A named asker",
        "When",
        "today at 00:00",
        "Allowed",
        "test-only changes.",
        "asks it again under Needs you and tells the asker",
    ] {
        assert!(has(&view, words.as_bytes()), "{words}");
    }
    let list = f::find(view.tree(), Role::Link, "All projects · Needs you".as_bytes()).unwrap();
    assert_eq!(crate::href(&mut view, list, None).as_deref(), Some(b"/needs".as_slice()));
    let goal = f::find(view.tree(), Role::Link, b"Repair tests").unwrap();
    assert_eq!(crate::href(&mut view, goal, None).as_deref(), Some(b"/tasks/47".as_slice()));
    assert_eq!(
        press(&mut view, b"Overturn"),
        d::Action::Pages(pages::Act::Decided(pages::decided::Act::Overturn {
            project: f::PROJECT,
            number: row.number,
        }))
    );
    assert!(main(&view).iter().all(|node| !node.styles.as_slice().contains(&look::NEED_CARD)));
    row.facts.as_mut().unwrap().ended = Some(w::DecidedEnd { at: 12 * 60_000_000_000, done: true });
    deliver_decision_rows(&mut root, watch, &[row.clone()]);
    let ended = f::browser_page_view(&root);
    assert!(has(&ended, b"Landedtoday at 00:12"));
    assert!(f::find(ended.tree(), Role::Button, b"Overturn").is_none());
    row.overturned = true;
    deliver_decision_rows(&mut root, watch, &[row]);
    let view = f::browser_page_view(&root);
    assert!(f::find(view.tree(), Role::Status, b"Overturned").is_some());
    assert!(f::find(view.tree(), Role::Button, b"Overturn").is_none());
    assert!(!has(&view, b"asks it again under Needs you and tells the asker"));
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the table formats expected counts and project labels in both shells")]
fn decided_head_and_rows_follow_the_project_filter() {
    const REACHES: &[u8] = b"What reaches you";
    for (open, count, project, showing) in [
        (false, 0, None, 0),
        (true, 0, None, 0),
        (false, 4, None, 4),
        (true, 4, None, 4),
        (true, 1, None, 1),
        (true, 4, Some(f::PROJECT), 2),
        (false, 4, Some(f::SECOND_PROJECT), 2),
    ] {
        let mut root = decided_fixture(Filter { project, ..Filter::ALL }, count, open);
        for (mut view, browser) in [(f::browser_page_view(&root), true), (f::page_view(&root), false)] {
            let nodes = main(&view);
            let style = if browser { look::DECISION_ROW } else { look::DECISION };
            assert_eq!(nodes.iter().filter(|n| n.styles.as_slice().contains(&style)).count(), showing);
            let heading = format!("Decided for you · {showing}");
            assert_eq!(f::find(view.tree(), Role::Region, heading.as_bytes()).is_some(), showing > 0);
            if showing == 0 {
                assert!(!has(&view, b"were decided for you"));
                continue;
            }
            assert!(
                f::find(view.tree(), Role::Heading { level: 2 }, format!("Decided for you · {showing}").as_bytes())
                    .is_some()
            );
            assert_eq!(has(&view, b"for 24 hours, then in each task's history"), project.is_none() && !browser);
            assert!(f::find(view.tree(), Role::Link, b"Limits").is_none());
            assert_eq!(f::find(view.tree(), Role::Link, REACHES).is_some(), project.is_some() && browser);
            assert_eq!(f::find(view.tree(), Role::Button, REACHES).is_some(), project.is_some() && !browser);
            assert!(has(&view, b"Which approach?"));
            assert!(has(&view, b"Fixed the harness."));
            assert_eq!(has(&view, b"Allowed: test-only changes."), !browser);
            assert!(!has(&view, b"Tests are its area."));
            let name = if project == Some(f::SECOND_PROJECT) { "Second" } else { "Shop" };
            if browser {
                assert!(!has(&view, b"Decided task"));
            } else if project.is_some() {
                assert!(has(&view, "Decided task · 01:05".as_bytes()));
                assert!(!has(&view, "Shop ·".as_bytes()));
                assert!(!has(&view, "Second ·".as_bytes()));
            } else {
                assert!(has(&view, format!("{name} · Decided task · 01:05").as_bytes()));
            }
            if open && browser {
                let sentence = match showing {
                    1 => "One",
                    2 => "Two",
                    4 => "Four",
                    _ => unreachable!(),
                };
                let suffix = if showing == 1 { "was" } else { "were" };
                let heading = format!("One thing needs you. {sentence} {suffix} decided for you.");
                assert!(f::find(view.tree(), Role::Heading { level: 1 }, heading.as_bytes()).is_some());
            }
            let region = nodes
                .iter()
                .position(|n| n.role == Role::Region && n.name.as_deref() == Some(heading.as_bytes()))
                .unwrap();
            let done_or_list = nodes.iter().position(|n| n.role == Role::Heading { level: 1 }).unwrap();
            assert!(region > done_or_list);
            if let Some(project) = project {
                let expected = d::Action::Pages(pages::Act::Decided(pages::decided::Act::Limits { project }));
                if browser {
                    let reaches = f::find(view.tree(), Role::Link, REACHES).unwrap();
                    let me = root.pages().me(root.client());
                    assert_eq!(
                        crate::href(&mut view, reaches, me),
                        d::address::print(&Address::Settings { project }, me)
                    );
                    let action = crate::act(&mut view, reaches, Act::Press).unwrap();
                    assert_eq!(action, expected);
                    let mut out = Queue::uncapped();
                    event(&mut root, Event::Act { action }, &mut out);
                    assert!(out.iter().any(|request| *request
                        == d::Request::Show { address: Address::Settings { project }, replace: false }));
                } else {
                    let reaches = f::find(view.tree(), Role::Button, REACHES).unwrap();
                    let (node, act) =
                        f::terminal_command(view.tree(), &view.limits().tree, reaches, REACHES, heading.as_bytes());
                    assert_eq!(crate::act(&mut view, node, act), Some(expected));
                }
            }
            if browser {
                assert!(f::find(view.tree(), Role::Button, b"Overturn").is_none());
                continue;
            }
            let over = f::find(view.tree(), Role::Button, b"Overturn").unwrap();
            assert_eq!(
                crate::act(&mut view, over, Act::Press),
                Some(d::Action::Pages(pages::Act::Decided(pages::decided::Act::Overturn {
                    project: project.unwrap_or(f::PROJECT),
                    number: if project == Some(f::SECOND_PROJECT) { 2 } else { 1 }
                })))
            );
        }
    }
}

#[test]
fn closed_rows_say_short_without_repeating_the_title() {
    let mut questions = fixture_title(
        "Should a goal take both findings?\n\nRead both reports.",
        false,
        2,
        false,
        Filter::ALL,
        Some(b"triager"),
    );
    approvals(&mut questions, &[approval_row()], 0);

    let mut proposal = proposal(c::Proposer::Task(9));
    proposal.reason = words("Accept the plan. More context.");
    let mut funds = held(Some(c::HoldCategory::Budget));
    funds.task.chip.task = 11;
    funds.task.chip.title = words("Build the runner");
    let mut escalation = held(Some(c::HoldCategory::Stalled));
    escalation.task.chip.task = 12;
    escalation.task.chip.title = words("Ready page");
    let person = person();
    let person_task = person.task.task;
    let person_object = c::ObjectKey::PersonTask(person_task);
    let proposal_number = proposal.key.number;
    let other = kinds(&[
        (person_object, c::Read::PersonTask { task: person_task }, c::ReadValue::PersonTask(Box::new(person))),
        proposal_row(proposal),
        held_row(funds),
        held_row(escalation),
    ]);
    for (root, expected) in [
        (
            &questions,
            &[
                ("question", "Should a goal take both findings?", "triager", question_key(1)),
                ("approval", "Approve A change on Forgejo", "A change", NeedKey::Approval(approval_row().task)),
            ][..],
        ),
        (
            &other,
            &[
                (
                    "proposal",
                    "Accept the plan.",
                    "Task 9",
                    NeedKey::Task { task: 9, at: Some(TaskNeed::Proposal(proposal_number)) },
                ),
                (
                    "stuck",
                    "It stopped making progress.",
                    "Ready page",
                    NeedKey::Task { task: 12, at: Some(TaskNeed::Held) },
                ),
                ("funds", "31 of 40 used", "Build the runner", NeedKey::Task { task: 11, at: Some(TaskNeed::Held) }),
                (
                    "person task",
                    "Review the plan",
                    "Shop",
                    NeedKey::Task { task: person_task, at: Some(TaskNeed::PersonTask) },
                ),
            ][..],
        ),
    ] {
        let mut view = f::browser_page_view(root);
        for (kind, short, source, key) in expected {
            let tree = view.tree();
            let start = tree
                .nodes()
                .iter()
                .position(|node| {
                    node.styles.as_slice().contains(&look::NEED_ROW)
                        && node.name.as_deref()
                            == Some(if *kind == "funds" { b"31 of 40 used." } else { short.as_bytes() })
                })
                .unwrap_or_else(|| panic!("missing {kind} {short}: {}", String::from_utf8_lossy(&f::main_text(tree))));
            let row = super::inbox::subtree(tree, start);
            let property = |style| row.iter().find(|node| node.styles.as_slice().contains(&style)).unwrap();
            assert_eq!(property(look::NEED_KIND).name.as_deref(), Some(kind.as_bytes()));
            assert_eq!(property(look::NEED_ROW_TITLE).name.as_deref(), Some(short.as_bytes()));
            assert!(property(look::NEED_ROW_SOURCE).name.as_deref().unwrap().ends_with(source.as_bytes()));
            let age = property(look::NEED_AGE).id;
            let at = tree.nodes().iter().position(|node| node.id == age).unwrap();
            assert_eq!(f::node_text(tree, at).as_ref(), b"0 s");
            assert!(row.iter().all(|node| !node.styles.as_slice().contains(&look::NEED_OVERDUE)));
            let id = row[0].id;
            check_link(&mut view, root, id, &need_address(filter(root), *key));
        }
    }
}

fn styled_nodes(view: &crate::View, style: skein_ui::Style) -> &[skein_ui::Node] {
    let tree = view.tree();
    super::inbox::subtree(tree, super::inbox::styled(tree, style))
}

fn card_part(view: &crate::View, style: skein_ui::Style) -> &[skein_ui::Node] {
    let node = detail(view).iter().find(|n| n.styles.as_slice().contains(&style)).expect("styled card part");
    let tree = view.tree();
    let at = tree.nodes().iter().position(|n| n.id == node.id).unwrap();
    super::inbox::subtree(tree, at)
}

fn assert_list(view: &crate::View) {
    assert!(main(view)[0].styles.as_slice().contains(&look::NEEDS));
    assert!(main(view)[0].styles.as_slice().contains(&look::WORK_PAGE));
    assert!(!main(view).iter().any(|n| n.styles.as_slice().contains(&look::NEED_BOX)));
}

fn detail(view: &crate::View) -> &[skein_ui::Node] {
    assert!(main(view)[0].styles.as_slice().contains(&look::NEED_DETAIL));
    assert!(main(view)[0].styles.as_slice().contains(&look::WORK_PAGE));
    assert_eq!(closed_rows(view), []);
    let card = styled_nodes(view, look::NEED_BOX);
    assert_eq!(card[0].role, Role::Slot);
    assert!(card.iter().all(|n| !n.states.as_slice().contains(&skein_ui::State::FoldsAway)));
    assert!(f::find(view.tree(), Role::Button, b"Close").is_none());
    card
}

fn assert_place(view: &crate::View, place: &[u8]) {
    let nav = styled_nodes(view, look::NEED_NAV);
    let at = usize::try_from(nav[1].size).unwrap().checked_add(1).unwrap();
    assert_eq!(nav[at].role, Role::Text);
    assert_eq!(f::nodes_text(&nav[at..=at]).as_ref(), place);
}

fn closed_rows(view: &crate::View) -> Vec<skein_ui::NodeId> {
    main(view).iter().filter(|n| n.styles.as_slice().contains(&look::NEED_ROW)).map(|n| n.id).collect()
}

fn need_address(filter: Filter, key: NeedKey) -> Address {
    Address::InboxDetail { filter, detail: InboxDetail::Need(key) }
}

fn question_key(message: u64) -> NeedKey {
    NeedKey::Task { task: f::INBOX_TASK, at: Some(TaskNeed::Question(message)) }
}

fn went(root: &mut d::Domain, address: Address) {
    f::root_event(root, Event::Went { place: d::Place::Address(address) });
}

fn filter(root: &d::Domain) -> Filter {
    root.pages().address().inbox_filter().expect("inbox address")
}

fn addressed_object(root: &d::Domain, object: c::ObjectKey) -> Address {
    let inbox = root.pages().inbox().unwrap();
    let all = root.pages().needs().all(inbox, root.forge().approvals());
    let need = all
        .iter()
        .copied()
        .find(|need| match need {
            pages::findings::Need::Existing(need) => need.object() == Some(object),
            pages::findings::Need::Row(row) => row.card_key() == object,
            pages::findings::Need::Finding(_) => false,
        })
        .expect("standing need");
    need_address(inbox.filter, need.key().unwrap())
}

pub(super) fn open(root: &mut d::Domain, object: c::ObjectKey) {
    let address = addressed_object(root, object);
    went(root, address);
}

fn open_first(root: &mut d::Domain) {
    let inbox = root.pages().inbox().unwrap();
    let all = root.pages().needs().all(inbox, root.forge().approvals());
    let address = need_address(inbox.filter, all[0].key().unwrap());
    went(root, address);
}

fn at_first(mut root: d::Domain) -> d::Domain {
    open_first(&mut root);
    root
}

fn go(address: Address) -> d::Action {
    d::Action::Pages(pages::Act::Go { address })
}

fn check_link(view: &mut crate::View, root: &d::Domain, id: skein_ui::NodeId, address: &Address) {
    let me = root.pages().me(root.client());
    assert_eq!(view.tree().find(id).unwrap().role, Role::Link);
    assert_eq!(crate::href(view, id, me), d::address::print(address, me));
    assert_eq!(crate::act(view, id, Act::Press), Some(go(address.clone())));
}

fn requested(out: &Queue<d::Request>) -> Vec<(Address, bool)> {
    out.iter()
        .filter_map(|request| {
            if let d::Request::Show { address, replace } = request { Some((address.clone(), *replace)) } else { None }
        })
        .collect()
}

#[test]
fn needs_arrives_as_work_rows_and_links_keep_the_list_filter() {
    for (filter, kicker, sources) in [
        (
            Filter::ALL,
            "All projects · Needs you",
            ["in Shop › welcome-stall", "in Second › forge-cards", "in Shop › third"],
        ),
        (
            Filter { project: Some(f::PROJECT), kind: Some(d::address::Kind::Question), ..Filter::ALL },
            "Shop · Needs you",
            ["in welcome-stall", "in forge-cards", "in third"],
        ),
    ] {
        let mut root = fixture(QUESTION, false, 3, false, filter);
        let mut view = f::browser_page_view(&root);
        assert_list(&view);
        assert_eq!(styled(&view, look::WORK_KICKER).name.as_deref(), Some(kicker.as_bytes()));
        assert_eq!(styled(&view, look::WORK_HEADLINE).name.as_deref(), Some(b"Three things need you.".as_slice()));
        let head = styled_nodes(&view, look::WORK_SECTION_HEAD);
        assert_eq!(head[1].name.as_deref(), Some("Needs you · 3".as_bytes()));
        assert!(
            head.iter()
                .flat_map(|node| node.text.iter())
                .any(|run| run.run == skein_ui::Run::Strong && run.text.as_ref() == b"3")
        );
        assert!(head.iter().any(|n| n.name.as_deref() == Some(b"oldest first")));
        assert!(f::find(view.tree(), Role::Button, b"In temper serve").is_none());
        let list = styled_nodes(&view, look::WORK_ROWS);
        assert_eq!(list[0].role, Role::Slot);
        let rows = closed_rows(&view);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|id| list.iter().any(|node| node.id == *id)));
        for (i, id) in rows.iter().enumerate() {
            let at = view.tree().nodes().iter().position(|n| n.id == *id).unwrap();
            let row = super::inbox::subtree(view.tree(), at);
            let question = QUESTION.lines().next().unwrap().as_bytes();
            assert_eq!(row[0].name.as_deref(), Some(question));
            for (style, words) in [
                (look::NEED_KIND, b"question".as_slice()),
                (look::NEED_ROW_TITLE, question),
                (look::NEED_ROW_SOURCE, sources[i].as_bytes()),
            ] {
                assert!(row.iter().any(|n| n.styles.as_slice().contains(&style) && n.name.as_deref() == Some(words)));
            }
            check_link(&mut view, &root, *id, &need_address(filter, question_key(u64::try_from(i + 1).unwrap())));
        }
        let target = need_address(filter, question_key(2));
        let mut out = Queue::uncapped();
        let action = crate::act(&mut view, rows[1], Act::Press).unwrap();
        event(&mut root, Event::Act { action }, &mut out);
        assert_eq!(requested(&out), [(target.clone(), false)]);
        went(&mut root, target.clone());
        let mut view = f::browser_page_view(&root);
        detail(&view);
        assert!(has(&view, b"forge-cards"));
        assert_place(&view, b"2 of 3");
        let back = styled(&view, look::WORK_KICKER);
        assert_eq!(back.shortcut, None);
        let back = back.id;
        assert_eq!(skein_ui::outline::check(view.tree()), None);
        check_link(&mut view, &root, back, &Address::Inbox { filter });
        assert_eq!(root.pages().address(), &target);
    }
}

#[test]
fn need_facts_name_the_unjudged_chat_and_keep_the_clocks_and_home_path() {
    const MINUTE: u64 = 60_000_000_000;
    const ASKED: Wall = Wall::from_nanos((9 * 60 + 7) * MINUTE);
    const NOW: Wall = Wall::from_nanos((9 * 60 + 55) * MINUTE);
    let filter = Filter::ALL;
    let title = b"A chat about reports";
    let (mut root, watch, decisions) = fixture_watched(QUESTION, false, 1, false, filter, Some(title));
    deliver_asked(&mut root, decisions, None);
    let mut me = root.pages().me(root.client()).unwrap().clone();
    me.projects.get_mut(0).unwrap().name = words("fabrig");
    f::deliver_me(&mut root, skein_lib::Token::new(0), me);
    let mut row = documents::entry(object(1), f::PROJECT, 1, ASKED, None);
    row.bound = Some(c::waits::Bound::At { at: NOW, then: c::AtBound::Overdue });
    let path = List::from_boxed(Box::new([
        w::NeedNode { task: 71, kind: w::NeedNodeKind::Change },
        w::NeedNode { task: f::INBOX_TASK, kind: w::NeedNodeKind::Chat },
    ]));
    row.parts = List::from_boxed(Box::new([documents::need_part(&w::NeedPart {
        requester: Some(w::ChangeFrom { task: 71, title: b"Adjust the reports".as_slice().into() }),
        milestone: Some(w::ChangeFrom { task: 72, title: b"Report formats".as_slice().into() }),
        goal: Some(w::ChangeFrom { task: 73, title: b"Bundle".as_slice().into() }),
        path,
        card: None,
    })]));
    let doc = documents::inbox(List::from_boxed(Box::new([row])), 1, c::Count { value: 0, limited: false }, 0, false);
    let mut out = Queue::uncapped();
    f::needs::deliver_inbox(&mut root, watch, doc, &mut out);
    let mut view = f::browser_page_view(&root);
    crate::build(&mut view, &root, NOW, &mut Queue::uncapped());
    assert_eq!(styled(&view, look::NEED_ROW_SOURCE).name.as_deref(), Some("in fabrig › Bundle".as_bytes()));
    assert_eq!(f::nodes_text(styled_nodes(&view, look::NEED_AGE)).as_ref(), b"48 minOverdue");
    open(&mut root, object(1));
    crate::build(&mut view, &root, NOW, &mut Queue::uncapped());
    let facts = card_part(&view, look::TASKS_DETAIL_FACTS);
    let text = f::nodes_text(facts);
    for words in [
        "ThroughA chat about reports · your chat, which didn't judge it",
        "Asked48 min ago, at 09:07Overdue",
        "Why youasked of you directly",
    ] {
        assert!(
            skein_lib::bytes::find(&text, words.as_bytes()).is_some(),
            "{words}: {}",
            String::from_utf8_lossy(&text)
        );
    }
    for (name, task) in
        [("Report formats", 72), ("Bundle", 73), ("Adjust the reports", 71), ("A chat about reports", f::INBOX_TASK)]
    {
        let link = f::find(view.tree(), Role::Link, name.as_bytes()).unwrap();
        check_link(&mut view, &root, link, &Address::Task { task });
    }
    let (home, _) = home_card(&root, &f::browser_words());
    assert!(f::find(&home, Role::Paragraph, "change 71 → your chat 9: didn't judge it".as_bytes()).is_some());
}

#[test]
fn home_need_opening_controls_are_canonical_links() {
    for (across, project, href) in
        [(false, Some(f::PROJECT), b"/Shop/needs/9?at=question-1".as_slice()), (true, None, b"/needs/9?at=question-1")]
    {
        let root = root();
        let mut builder = skein_ui::Builder::new(&f::tree_limits());
        let mut bindings = crate::frame::Bindings::new(128);
        crate::pages::home_cards::cards(
            &mut builder,
            &root,
            &[needs::Need::Card(open_card(&root))],
            across,
            &f::browser_words(),
            &mut bindings,
            &mut crate::words::Times::new(f::NOW),
        );
        let tree = builder.finish();
        let me = root.pages().me(root.client());
        for name in [b"Tell it something else".as_slice(), b"More"] {
            let node = tree
                .nodes()
                .iter()
                .find(|node| node.role == Role::Link && node.name.as_deref() == Some(name))
                .expect("Home link");
            let address = need_address(Filter { project, ..Filter::ALL }, question_key(1));
            let link = node.link.expect("a link with an href");
            assert_eq!(node.binding, Some(link));
            assert_eq!(bindings.decode(link.token, Act::Press), Some(go(address.clone())));
            let url = d::address::print(&address, me).unwrap();
            assert_eq!(url.as_ref(), href);
            let resolved = match d::address::parse(&url) {
                d::Place::Address(address) => address,
                d::Place::Named { name, page } => pages::resolve_name(me.expect("named link has me"), &name, page),
                other @ (d::Place::Root
                | d::Place::Approve { .. }
                | d::Place::Authorize { .. }
                | d::Place::AuthorizeMalformed
                | d::Place::Missing
                | d::Place::Public(_)) => panic!("expected a page address: {other:?}"),
            };
            assert_eq!(resolved, address);
        }
    }
}

#[test]
fn need_arrows_replace_in_list_order_without_wrapping() {
    let mut root = root();
    let filter = filter(&root);
    let mut out = Queue::uncapped();
    for (current, name, shortcut, next) in [
        (1, b"Next need".as_slice(), Shortcut::RIGHT, 2),
        (2, b"Next need", Shortcut::RIGHT, 3),
        (3, b"Previous need", Shortcut::LEFT, 2),
        (2, b"Previous need", Shortcut::LEFT, 1),
    ] {
        open(&mut root, object(current));
        let mut view = f::browser_page_view(&root);
        detail(&view);
        if current == 1 {
            assert_step_disabled(&mut view, b"Previous need");
        }
        if current == 3 {
            assert_step_disabled(&mut view, b"Next need");
        }
        let id = f::find(view.tree(), Role::Button, name).unwrap();
        assert_eq!(view.tree().find(id).unwrap().shortcut, Some(shortcut));
        let action = press(&mut view, name);
        assert_eq!(action, d::Action::Pages(pages::Act::StepNeed { key: question_key(next) }));
        out.clear();
        event(&mut root, Event::Act { action }, &mut out);
        assert_eq!(requested(&out), [(need_address(filter, question_key(next)), true)]);
    }
}

fn assert_step_disabled(view: &mut crate::View, name: &[u8]) {
    let button = styled_nodes(view, look::NEED_NAV).iter().find(|node| node.name.as_deref() == Some(name)).unwrap();
    assert!(button.states.as_slice().contains(&skein_ui::State::Disabled));
    assert!(button.shortcut.is_none());
    let id = button.id;
    assert_eq!(crate::act(view, id, Act::Press), None);
}

const ACCEPT_CLAIM: u32 = 3;
const ACCEPT_PULL: u64 = 48;
const ACCEPT_QUESTION: &[u8] = b"Does #48 fix finding 2/2: The model picker keeps a later choice?";

fn acceptance_finding(raised: bool) -> w::FindingRow {
    let mut row = f::groups::bugs()[0].clone();
    row.state = w::FindingState::Claimed;
    row.claim = Some(w::FindingClaimRow {
        number: ACCEPT_CLAIM,
        change: 404,
        pull: Some(ACCEPT_PULL),
        integrated: Some(30),
        test: None,
    });
    row.ask = Some(w::FindingAskRow {
        claim: ACCEPT_CLAIM,
        asked: Some(if raised { 99 } else { 73 }),
        since: 30,
        raised,
        why: None,
    });
    row
}

#[test]
fn an_acceptance_card_asks_about_the_pull_and_binds_answers_to_its_claim() {
    use pages::findings::{Act as F, Id, Mode};
    let row = acceptance_finding(false);
    let id = Id { project: f::groups::PROJECT, number: row.number };
    let mut root = f::groups::fixture(&[], &[], &[row], false);
    let view = f::browser_page_view(&root);
    assert!(f::find(view.tree(), Role::Link, ACCEPT_QUESTION).is_some());
    let address = need_address(filter(&root), NeedKey::Finding(id));
    went(&mut root, address);
    let mut view = f::browser_page_view(&root);
    let bound = |act| d::Action::Pages(pages::Act::Finding(act));
    assert_eq!(styled(&view, look::FLOW_Q).name.as_deref(), Some(ACCEPT_QUESTION));
    assert_eq!(press(&mut view, b"Accept"), bound(F::Answer { id, claim: ACCEPT_CLAIM, accept: true }));
    let action = press(&mut view, b"Reject");
    assert_eq!(action, bound(F::Show { id, mode: Mode::Reject { claim: ACCEPT_CLAIM } }));
    event(&mut root, Event::Act { action }, &mut Queue::uncapped());
    let mut view = f::browser_page_view(&root);
    let reject = f::find(view.tree(), Role::Button, b"Reject with reason").unwrap();
    assert_eq!(crate::act(&mut view, reject, Act::Press), None);
    let field = f::find(view.tree(), Role::TextField, b"Reason").unwrap();
    let reason = b"The reset still fails";
    let action = crate::act(&mut view, field, Act::Input { value: reason.as_slice().into() }).unwrap();
    assert_eq!(action, bound(F::RejectReason { id, claim: ACCEPT_CLAIM, words: reason.as_slice().into() }));
    event(&mut root, Event::Act { action }, &mut Queue::uncapped());
    let mut view = f::browser_page_view(&root);
    assert_eq!(press(&mut view, b"Reject with reason"), bound(F::Answer { id, claim: ACCEPT_CLAIM, accept: false }));
    assert!(f::find(view.tree(), Role::Button, b"Backlog").is_none());
}

#[test]
fn a_finding_acceptance_reason_names_the_pull_or_the_late_party_and_groups_in_the_plural() {
    use pages::findings::{Need, why};
    for (raised, singular, plural) in [
        (
            false,
            "Reached you because its fix landed in #48 and only a person can say whether it fixes it.",
            "These reached you because their fixes landed and only a person can say whether they fix them.",
        ),
        (
            true,
            "Reached you because party 99 hasn’t answered in six hours.",
            "These reached you because the persons asked haven’t answered in six hours.",
        ),
    ] {
        let root = f::groups::fixture(&[], &[], &[acceptance_finding(raised)], false);
        let cards = root.pages().needs().findings().cards();
        let card = cards[0];
        let why = why(&root, Need::Finding(card)).unwrap();
        for words in [f::browser_words(), f::words()] {
            assert_eq!(crate::shared::why_finding(&root, &words, card, false).as_deref(), Some(singular.as_bytes()));
            assert_eq!(crate::shared::why_words(&root, &words, &why, true).as_deref(), Some(plural.as_bytes()));
        }
    }
}

#[test]
fn a_finding_neighbour_opens_as_a_finding() {
    let rows = f::groups::bugs();
    let finding = &rows[0];
    let id = pages::findings::Id { project: f::groups::PROJECT, number: finding.number };
    let mut root = f::groups::fixture(&[QUESTION], &[], &rows[..1], false);
    let key = NeedKey::Finding(id);
    let list_view = f::browser_page_view(&root);
    let index = list_view
        .tree()
        .nodes()
        .iter()
        .position(|n| n.role == Role::Link && n.name.as_deref() == Some(&finding.title))
        .unwrap();
    let row = super::inbox::subtree(list_view.tree(), index);
    assert!(row[0].styles.as_slice().contains(&look::NEED_ROW));
    assert!(
        row.iter().any(|n| n.styles.as_slice().contains(&look::NEED_KIND) && n.name.as_deref() == Some(b"finding"))
    );
    let link = row[0].id;
    let address = need_address(filter(&root), key);
    check_link(&mut { list_view }, &root, link, &address);
    open(&mut root, object(1));
    let all = root.pages().needs().all(root.pages().inbox().unwrap(), root.forge().approvals());
    assert_eq!(all.len(), 2);
    let direction = if all[0].key() == Some(key) { b"Previous need".as_slice() } else { b"Next need" };
    drop(all);
    let mut view = f::browser_page_view(&root);
    let action = press(&mut view, direction);
    assert_eq!(action, d::Action::Pages(pages::Act::StepNeed { key }));
    let mut out = Queue::uncapped();
    event(&mut root, Event::Act { action }, &mut out);
    assert_eq!(requested(&out), [(address.clone(), true)]);
    went(&mut root, address);
    let view = f::browser_page_view(&root);
    detail(&view);
    assert_eq!(styled(&view, look::FLOW_Q).name.as_deref(), Some(finding.title.as_ref()));
}

#[test]
fn held_choices_replace_with_the_successor_then_the_list_and_undo_stays_there() {
    let mut root = fixture(QUESTION, false, 3, true, Filter::ALL);
    open(&mut root, object(2));
    assert_place(&f::browser_page_view(&root), b"2 of 3+");
    for (message, address) in
        [(2, need_address(Filter::ALL, question_key(3))), (3, Address::Inbox { filter: Filter::ALL })]
    {
        let mut view = f::browser_page_view(&root);
        let action = press(&mut view, b"In temper serve");
        assert_eq!(
            action,
            expected(needs::Act::Choose { object: object(message), words: b"In temper serve".as_slice().into() })
        );
        let mut out = Queue::uncapped();
        event(&mut root, Event::Act { action }, &mut out);
        assert_eq!(requested(&out), [(address.clone(), true)]);
        went(&mut root, address.clone());
        let mut view = f::browser_page_view(&root);
        if message == 2 {
            assert_place(&view, b"3 of 3+");
        } else {
            assert_list(&view);
            assert!(has(&view, "Answered · 1".as_bytes()));
            let line = styled_nodes(&view, look::DECISION_ROW);
            assert_eq!(line[0].role, Role::Slot);
            assert_eq!(styled(&view, look::DECISION_TIME).name.as_deref(), Some(b"00:00".as_slice()));
            assert!(line.iter().all(|n| n.role != Role::Link));
            for style in [
                look::DECISION_TIME,
                look::DECISION_WORDS,
                look::DECISION_QUESTION,
                look::DECISION_TOOK,
                look::DECISION_STATUS,
                look::DECISION_LANDED,
            ] {
                assert!(
                    line.iter().any(|n| n.styles.as_slice().contains(&style)),
                    "missing decision row part {style:?}"
                );
            }
            assert!(skein_lib::bytes::find(&f::nodes_text(line), "thirdIn temper serve✓".as_bytes()).is_some());
        }
        let undo = press(&mut view, b"Undo");
        assert_eq!(undo, expected(needs::Act::Undo { subject: needs::Subject::Object(object(message)) }));
        out.clear();
        event(&mut root, Event::Act { action: undo }, &mut out);
        assert!(out.is_empty());
        assert_eq!(root.pages().address(), &address);
    }
}

#[test]
fn empty_column_until_delivered_and_terminal_keeps_its_list() {
    let (pending, _, _) = f::root_at(Address::Inbox { filter: Filter::ALL }, &f::domain_limits());
    let view = f::browser_page_view(&pending);
    assert_eq!(main(&view).len(), 1);
    let mut pending = f::ReadPage::new(Address::Inbox { filter: Filter::ALL });
    let row = documents::entry(object(f::INBOX_QUESTION), f::PROJECT, f::INBOX_POSITION, Wall::EPOCH, None);
    let rows = List::from_boxed(Box::new([row]));
    let count = rows.len();
    pending.up(jig_client::Up::Watched {
        watch: pending.inbox.unwrap(),
        event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(documents::inbox(
            rows,
            count,
            c::Count { value: 0, limited: false },
            0,
            false,
        )))),
    });
    let view = f::browser_page_view(&pending.root);
    assert_eq!(main(&view).len(), 1);
    let (mut root, _, decided) = fixture_watched(QUESTION, false, 1, false, Filter::ALL, None);
    let view = f::browser_page_view(&root);
    assert_eq!(closed_rows(&view).len(), 1, "the row is kept while the card gets its reach");
    assert_list(&view);
    let terminal = f::page_view(&root);
    assert!(has(&terminal, b"Fix the dropped watch"));
    assert!(!has(&terminal, b"Reached you because"));
    deliver_asked(&mut root, decided, None);
    open_first(&mut root);
    assert!(has(&f::browser_page_view(&root), b"asked of you directly"));
    let view = f::page_view(&root);
    assert!(f::find(view.tree(), Role::Heading { level: 1 }, b"Inbox").is_some());
    assert!(main(&view).iter().any(|n| n.styles.as_slice().contains(&look::FILTERS)));
}

#[test]
fn answered_lines_expire_and_schedule_the_oldest_end() {
    let mut root = root();
    choose(&mut root, 1);
    let mut view = f::browser_page_view(&root);
    let deadline = Wall::from_nanos(needs::ANSWERED_ON_NEEDS.as_nanos());
    crate::build(
        &mut view,
        &root,
        Wall::from_nanos(deadline.as_nanos().checked_sub(1).unwrap()),
        &mut Queue::uncapped(),
    );
    assert!(main(&view).iter().any(|n| n.styles.as_slice().contains(&look::DECISION_ROW)));
    assert_eq!(view.next_change(), Some(deadline));
    crate::build(&mut view, &root, deadline, &mut Queue::uncapped());
    assert!(!main(&view).iter().any(|n| n.styles.as_slice().contains(&look::DECISION_ROW)));
}

fn report_row(task: u64, bound: u32) -> (c::ObjectKey, c::Read, c::ReadValue) {
    let mut person = person();
    person.task.task = task;
    person.task.title = words("Drop the flaky test?");
    person.spec.specification.words = words("Drop the flaky test?\nChoice: Drop it\nChoice: Keep it");
    person.contract = c::TaskContractDocument::Report { words: bound };
    person.acts = offers(&[c::ActKind::Answer]);
    (c::ObjectKey::PersonTask(task), c::Read::PersonTask { task }, c::ReadValue::PersonTask(Box::new(person)))
}

const REPORT_REFUSAL: &[u8] = b"Limit reached: words are at most 1 bytes";

#[test]
fn a_choice_past_the_report_bound_stays_on_the_card_and_opens_its_reply() {
    let row = report_row(f::INBOX_TASK, 1);
    let object = row.0;
    let mut root = at_first(kinds(&[row]));
    let mut browser = f::browser_page_view(&root);
    let action = press(&mut browser, b"Drop it");
    assert_eq!(
        action,
        d::Action::Pages(pages::Act::Needs(needs::Act::Choose { object, words: b"Drop it".as_slice().into() }))
    );
    f::root_event(&mut root, Event::Act { action });
    for (view, terminal) in [(f::browser_page_view(&root), false), (f::page_view(&root), true)] {
        assert!(f::find(view.tree(), Role::Status, REPORT_REFUSAL).is_some());
        assert!(!view.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&look::TOAST)));
        let name = if terminal { b"Answer in words".as_slice() } else { b"Tell it something else" };
        let id = f::find(view.tree(), Role::Disclosure, name).expect("reply");
        assert!(view.tree().find(id).unwrap().states.as_slice().contains(&skein_ui::State::Expanded));
    }
}

#[test]
fn a_report_reply_draws_its_excess_and_disables_sending() {
    const OVER: &[u8] = b"That's 1 character over what one message holds.";
    let row = report_row(f::INBOX_TASK, 1);
    let object = row.0;
    let mut root = at_first(kinds(&[row]));
    for (draft, excess) in [("é", true), ("x", false)] {
        f::root_event(
            &mut root,
            Event::Act { action: d::Action::Pages(pages::Act::CardWords { object, words: draft.as_bytes().into() }) },
        );
        for (view, send) in
            [(f::browser_page_view(&root), b"Send".as_slice()), (f::page_view(&root), b"Answer".as_slice())]
        {
            let button = f::find(view.tree(), Role::Button, send).expect("reply's send");
            let node = view.tree().nodes().iter().find(|node| node.id == button).unwrap();
            assert_eq!(node.states.as_slice().contains(&skein_ui::State::Disabled), excess);
            assert_eq!(f::find(view.tree(), Role::Status, OVER).is_some(), excess);
        }
    }
}

#[test]
fn a_report_contract_refusal_is_said_on_the_closed_row() {
    let row = report_row(f::INBOX_TASK, 1);
    let object = row.0;
    let other = report_row(f::INBOX_TASK + 1, 4096);
    let next = other.0;
    let mut root = kinds(&[row, other]);
    act(&mut root, needs::Act::Choose { object, words: b"x".as_slice().into() });
    let env = Env { now: Time::ZERO.saturating_add(needs::HOLD), wall: f::NOW, limits: limits() };
    let attempt = super::toast::sent_answer(&mut root, &env);
    open(&mut root, next);
    super::toast::refuse_answer(
        &mut root,
        &env,
        attempt,
        c::Refusal::Limit { which: c::Limit::Admission { which: c::AdmissionLimit::Contract } },
    );
    let list = Address::Inbox { filter: filter(&root) };
    went(&mut root, list);
    let view = f::browser_page_view(&root);
    let row = super::inbox::subtree(view.tree(), super::inbox::styled(view.tree(), look::NEED_ROW));
    assert!(f::nodes_text(row).ends_with(REPORT_REFUSAL));
    for view in [view, f::page_view(&root)] {
        let at = super::inbox::styled(view.tree(), look::TOAST);
        assert_eq!(
            f::node_text(view.tree(), at).as_ref(),
            "Not answered: “Drop the flaky test?”. Limit reached: words are at most 1 bytes".as_bytes()
        );
    }
    open(&mut root, object);
    for view in [f::browser_page_view(&root), f::page_view(&root)] {
        assert!(f::find(view.tree(), Role::Status, REPORT_REFUSAL).is_some(), "opening does not clear a refusal");
    }
}

#[test]
fn an_answer_lost_or_never_sent_has_words() {
    for (outcome, expected) in [
        (jig_client::Outcome::Lost, b"It is not known whether this answer arrived.".as_slice()),
        (jig_client::Outcome::Unsent, b"This answer was not sent.".as_slice()),
    ] {
        for words in [f::browser_words(), f::words()] {
            let mut builder = skein_ui::Builder::new(&f::tree_limits());
            crate::confirm::answer_refusal(&mut builder, &words, &outcome);
            let tree = builder.finish();
            assert!(f::find(&tree, Role::Status, expected).is_some());
            assert_eq!(crate::shared::answer_feedback(&outcome, &words).words().as_ref(), expected);
        }
    }
}

#[test]
fn refused_answers_reopen_with_the_engines_words_on_the_card() {
    let mut root = root();
    choose(&mut root, 1);
    let env = Env { now: Time::ZERO.saturating_add(needs::HOLD), wall: f::NOW, limits: limits() };
    let attempt = super::toast::sent_answer(&mut root, &env);
    super::toast::refuse_answer(&mut root, &env, attempt, c::Refusal::NotOffered);
    open(&mut root, object(1));
    let view = f::browser_page_view(&root);
    assert!(has(&view, b"welcome-stall"));
    assert!(has(&view, b"not offered"));
    let refused =
        main(&view).iter().position(|n| n.role == Role::Status || n.role == Role::Alert).expect("refusal on main");
    let choices = main(&view).iter().position(|n| n.styles.as_slice().contains(&look::ASK_CHOICES)).unwrap();
    assert!(refused < choices);
    let terminal = f::page_view(&root);
    assert!(f::find(terminal.tree(), Role::Status, b"This act is not offered").is_some());
}

#[test]
fn unnamed_cards_and_answered_lines_use_task_number() {
    let mut root = fixture_title(QUESTION, false, 1, false, Filter::ALL, Some(b""));
    open(&mut root, object(1));
    let view = f::browser_page_view(&root);
    assert!(f::find(view.tree(), Role::Link, b"Task 9").is_some());
    choose(&mut root, 1);
    went(&mut root, Address::Inbox { filter: Filter::ALL });
    let view = f::browser_page_view(&root);
    assert_eq!(styled(&view, look::DECISION_QUESTION).name.as_deref(), Some(b"Task 9".as_slice()));
}

fn word_person(words: &str, words_cut: bool, document_cut: bool, requester: c::Requester) -> d::Domain {
    word_person_read(words, words_cut, document_cut, requester, None)
}

fn word_person_read(
    words: &str,
    words_cut: bool,
    document_cut: bool,
    requester: c::Requester,
    whole: Option<c::ReadResult>,
) -> d::Domain {
    let mut person = person();
    person.task.task = f::INBOX_TASK;
    person.task.title = self::words(words.split('\n').next().unwrap());
    person.spec.specification.words =
        c::DocumentText { bytes: c::Text::new(words.as_bytes().into(), 4096).unwrap(), cut: words_cut };
    person.spec.cut = document_cut;
    person.contract = c::TaskContractDocument::Report { words: 4096 };
    person.requester = requester;
    person.since = Some(Wall::EPOCH);
    person.acts = offers(&[c::ActKind::Answer]);
    kinds_read(
        &[(
            c::ObjectKey::PersonTask(person.task.task),
            c::Read::PersonTask { task: person.task.task },
            c::ReadValue::PersonTask(Box::new(person)),
        )],
        whole,
    )
}

fn finished_person(whole: bool) -> d::Domain {
    let result = if whole {
        c::ReadResult::Value(c::ReadValue::TaskText(Box::new(c::TaskText {
            task: f::INBOX_TASK,
            field: c::TaskTextField::Specification,
            from: 0,
            total: u64::try_from(QUESTION.len()).unwrap(),
            next: None,
            text: c::Text::new(QUESTION.as_bytes().into(), 4096).unwrap(),
        })))
    } else {
        c::ReadResult::None(c::ReadNone::Busy)
    };
    word_person_read("Fix the dropped watch", true, false, c::Requester::Task(42), Some(result))
}

fn proposal_row(p: c::Proposal) -> (c::ObjectKey, c::Read, c::ReadValue) {
    (c::ObjectKey::Proposal(p.key), c::Read::Proposal { proposal: p.key }, c::ReadValue::Proposal(Box::new(p)))
}

fn held_row(h: c::Escalation) -> (c::ObjectKey, c::Read, c::ReadValue) {
    (
        c::ObjectKey::Escalation(h.task.chip.task),
        c::Read::Escalation { task: h.task.chip.task },
        c::ReadValue::Escalation(Box::new(h)),
    )
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the view scenario constructs long titles and expected lines")]
fn from_lines_cut_each_task_title_and_keep_eighty_characters() {
    let long = "abcd ".repeat(20).trim_end().to_owned();
    let cut = format!("{}…", vec!["abcd"; 16].join(" "));
    for (title, expected) in [(long, cut), ("x".repeat(80), "x".repeat(80))] {
        let mut task = milestone_task(true);
        task.chip.title = words(&title);
        for chip in task.lineage_chips.iter_mut() {
            chip.title = words(&title);
        }
        let root = at_first(f::needs::with_task(task, Filter::ALL));
        let view = f::browser_page_view(&root);
        assert_eq!(
            f::nodes_text(card_part(&view, look::NEED_FACT_WIDE)).as_ref(),
            format!("InShop › {expected} › {expected} › {expected}").as_bytes()
        );
        let from = card_part(&view, look::NEED_FACT_WIDE);
        let links: Vec<_> =
            from.iter().filter(|n| n.role == Role::Link && n.name.as_deref() != Some(b"Shop")).collect();
        assert_eq!(links.len(), 3);
        for link in links {
            assert_eq!(link.name.as_deref(), Some(expected.as_bytes()));
            let at = view.tree().nodes().iter().position(|n| n.id == link.id).unwrap();
            assert_eq!(f::node_text(view.tree(), at).as_ref(), expected.as_bytes());
        }
        let terminal = f::page_view(&root);
        assert!(has(&terminal, format!("Shop › {expected} › T9 {expected}").as_bytes()));
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the view scenario constructs long titles and expected lines")]
fn held_person_and_funds_cards_cut_titles_before_joining_lines() {
    let long = "abcd ".repeat(20).trim_end().to_owned();
    let cut = format!("{}…", vec!["abcd"; 16].join(" "));
    let mut held = held(Some(c::HoldCategory::Stalled));
    held.task.chip.title = words(&long);
    let mut funds = held.clone();
    funds.task.hold.as_mut().unwrap().reason = c::HoldCategory::Budget;
    let mut person = person();
    person.task.title = words(&long);
    for (row, heading) in [
        (held_row(held), Some("It stopped making progress.")),
        (held_row(funds), Some("31 of 40 used.")),
        (
            (
                c::ObjectKey::PersonTask(person.task.task),
                c::Read::PersonTask { task: person.task.task },
                c::ReadValue::PersonTask(Box::new(person)),
            ),
            None,
        ),
    ] {
        let number = crate::pages::inbox::source_task(row.0).unwrap();
        let root = at_first(kinds(&[row]));
        let view = f::browser_page_view(&root);
        assert_eq!(
            main(&view).iter().find(|n| n.styles.as_slice().contains(&look::FLOW_Q)).and_then(|n| n.name.as_deref()),
            Some(heading.unwrap_or(&cut).as_bytes())
        );
        if heading.is_some() {
            assert!(f::find(view.tree(), Role::Link, cut.as_bytes()).is_some());
        }
        assert!(!has(&view, long.as_bytes()));
        let terminal = f::page_view(&root);
        assert!(has(&terminal, format!("T{number} {cut}").as_bytes()));
        assert!(f::find(terminal.tree(), Role::Heading { level: 3 }, cut.as_bytes()).is_some());
        assert!(!has(&terminal, long.as_bytes()));
    }
}

const CHAT_NAME: &[u8] = b"Runner follow-up";
const CHAT_FIRST_WORDS: &str = "Release the runner";
const CHAT_MORE_WORDS: &[u8] = b"It waits on CI.";

fn named_hold(reason: c::HoldCategory, spec: &str, cut: bool) -> d::Domain {
    let mut held = held(Some(reason));
    held.task.chip.title = f::delegation::document(CHAT_NAME);
    held.task.spec.specification.words = words(spec);
    held.task.spec.specification.words.cut = cut;
    at_first(kinds(&[held_row(held)]))
}

#[test]
fn named_hold_details_keep_the_first_words_and_cut_notice() {
    for (reason, spec, cut) in [
        (c::HoldCategory::Stalled, CHAT_FIRST_WORDS, false),
        (c::HoldCategory::Budget, "Release the runner\nIt waits on CI.", true),
    ] {
        let root = named_hold(reason, spec, cut);
        let browser = f::browser_page_view(&root);
        let from = card_part(&browser, look::NEED_FACT_WIDE);
        assert!(from.iter().any(|node| node.role == Role::Link && node.name.as_deref() == Some(CHAT_NAME)));
        let terminal = f::page_view(&root);
        assert!(f::find(terminal.tree(), Role::Heading { level: 3 }, CHAT_NAME).is_some());
        for view in [browser, terminal] {
            assert!(has(&view, CHAT_FIRST_WORDS.as_bytes()), "missing the original first words");
            assert_eq!(has(&view, CHAT_MORE_WORDS), cut);
            assert_eq!(has(&view, b"Some facts were omitted from this document."), cut);
        }
    }
}

#[test]
fn home_keeps_the_first_words_of_named_holds() {
    for reason in [c::HoldCategory::Stalled, c::HoldCategory::Budget] {
        let root = named_hold(reason, CHAT_FIRST_WORDS, false);
        for words in [f::browser_words(), f::words()] {
            let (tree, _) = home_card(&root, &words);
            let from = super::inbox::subtree(&tree, super::inbox::styled(&tree, look::NEED_FROM));
            assert!(from.iter().any(|node| node.role == Role::Link && node.name.as_deref() == Some(CHAT_NAME)));
            assert!(skein_lib::bytes::find(&f::text(&tree), CHAT_FIRST_WORDS.as_bytes()).is_some());
        }
    }
}

#[test]
fn the_terminal_inbox_keeps_words_under_a_person_tasks_name() {
    let mut person = person();
    person.task.title = f::delegation::document(CHAT_NAME);
    person.spec.specification.words = words(CHAT_FIRST_WORDS);
    let root = at_first(kinds(&[person_row(person)]));
    let terminal = f::page_view(&root);
    assert!(f::find(terminal.tree(), Role::Heading { level: 3 }, CHAT_NAME).is_some());
    assert!(has(&terminal, CHAT_FIRST_WORDS.as_bytes()));
}

#[test]
fn complete_title_only_held_card_words_are_omitted() {
    held_card_words("Release the runner", false, false, c::HoldCategory::Stalled);
}

#[test]
fn complete_title_only_funds_card_words_are_omitted() {
    held_card_words("Release the runner", false, false, c::HoldCategory::Budget);
}

#[test]
fn complete_title_only_person_card_words_are_omitted() {
    person_card_words("Release the runner", false, false);
}

#[test]
fn held_card_bodies_keep_only_body_words_in_the_browser_and_whole_words_in_the_terminal() {
    held_card_words("Release the runner\nIt waits on CI.", false, true, c::HoldCategory::Stalled);
}

#[test]
fn funds_card_bodies_keep_only_body_words_in_the_browser_and_whole_words_in_the_terminal() {
    held_card_words("Release the runner\nIt waits on CI.", false, true, c::HoldCategory::Budget);
}

#[test]
fn person_card_bodies_keep_only_body_words_in_the_browser_and_whole_words_in_the_terminal() {
    person_card_words("Release the runner\nIt waits on CI.", false, true);
}

#[test]
fn partial_title_only_held_card_words_keep_the_cut_notice() {
    held_card_words("Release the runner", true, true, c::HoldCategory::Stalled);
}

#[test]
fn partial_title_only_funds_card_words_keep_the_cut_notice() {
    held_card_words("Release the runner", true, true, c::HoldCategory::Budget);
}

#[test]
fn partial_title_only_person_card_words_keep_the_cut_notice() {
    person_card_words("Release the runner", true, true);
}

fn held_card_words(written: &str, cut: bool, drawn: bool, reason: c::HoldCategory) {
    let mut held = held(Some(reason));
    held.task.chip.title = words("Release the runner");
    held.task.spec.specification.words = words(written);
    held.task.spec.specification.words.cut = cut;
    card_words(held_row(held), written, cut, drawn);
}

fn person_card_words(written: &str, cut: bool, drawn: bool) {
    let mut person = person();
    person.task.title = words("Release the runner");
    person.spec.specification.words = words(written);
    person.spec.specification.words.cut = cut;
    card_words(person_row(person), written, cut, drawn);
}

fn person_row(person: c::PersonTask) -> (c::ObjectKey, c::Read, c::ReadValue) {
    (
        c::ObjectKey::PersonTask(person.task.task),
        c::Read::PersonTask { task: person.task.task },
        c::ReadValue::PersonTask(Box::new(person)),
    )
}

fn card_words(row: (c::ObjectKey, c::Read, c::ReadValue), written: &str, cut: bool, drawn: bool) {
    let root = at_first(kinds(&[row]));
    for (view, browser) in [(f::browser_page_view(&root), true), (f::page_view(&root), false)] {
        let paragraphs: Vec<_> = view
            .tree()
            .nodes()
            .iter()
            .enumerate()
            .filter(|(_, n)| n.role == Role::Paragraph)
            .map(|(at, _)| f::nodes_text(super::inbox::subtree(view.tree(), at)))
            .collect();
        assert_eq!(
            paragraphs.iter().any(|text| skein_lib::bytes::find(text, b"Release the runner").is_some()),
            drawn && !browser,
            "{written}, cut={cut}, browser={browser}"
        );
        assert_eq!(has(&view, b"It waits on CI."), written.contains('\n'));
        assert_eq!(has(&view, b"Some facts were omitted from this document."), cut);
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the view scenario constructs long titles and expected lines")]
fn a_reasonless_batch_uses_the_cut_title_without_cutting_reasons() {
    let long = "abcd ".repeat(20).trim_end().to_owned();
    let cut = format!("{}…", vec!["abcd"; 16].join(" "));
    for reason in ["", long.as_str()] {
        let mut proposal = proposal(c::Proposer::Task(9));
        proposal.reason = words(reason);
        let c::ProposalAction::Batch(tasks) = &mut proposal.action else { panic!("batch") };
        tasks.get_mut(0).unwrap().spec.specification.words = words(&long);
        let root = at_first(kinds(&[proposal_row(proposal)]));
        let card = root.pages().inbox().unwrap().cards.get(0).unwrap();
        for w in [f::browser_words(), f::words()] {
            assert_eq!(crate::shared::proposal_line(card, &w).as_deref(), Some(cut.as_bytes()));
        }
        let view = f::browser_page_view(&root);
        assert_eq!(
            styled(&view, look::FLOW_Q).name.as_deref(),
            Some(if reason.is_empty() { cut.as_bytes() } else { long.as_bytes() })
        );
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the view scenario constructs long titles and expected lines")]
fn answered_lines_cut_titles_not_answers_or_task_addresses() {
    let long = "abcd ".repeat(20).trim_end().to_owned();
    let cut = format!("{}…", vec!["abcd"; 16].join(" "));
    let mut root = fixture_title(QUESTION, false, 1, false, Filter::ALL, Some(long.as_bytes()));
    choose(&mut root, 1);
    let browser = f::browser_page_view(&root);
    let row = styled_nodes(&browser, look::DECISION_ROW);
    assert!(row.iter().all(|n| n.role != Role::Link));
    assert_eq!(styled(&browser, look::DECISION_QUESTION).name.as_deref(), Some(cut.as_bytes()));
    assert_eq!(styled(&browser, look::DECISION_TOOK).name.as_deref(), Some(b"In the store".as_slice()));
    let mut terminal = f::page_view(&root);
    let nodes = styled_nodes(&terminal, look::ANSWERED);
    let link = nodes.iter().find(|n| n.role == Role::Link).unwrap();
    assert_eq!(link.name.as_deref(), Some(cut.as_bytes()));
    assert!(skein_lib::bytes::find(&f::nodes_text(nodes), b"In the store").is_some());
    let id = link.id;
    assert_eq!(crate::act(&mut terminal, id, Act::Press), Some(go(Address::Task { task: f::INBOX_TASK })));
}

fn ordered(view: &crate::View) {
    let positions: Vec<_> = [look::NEED_KIND, look::FLOW_Q, look::ASK_CONTEXT, look::ASK_CHOICES]
        .iter()
        .filter_map(|style| main(view).iter().position(|node| node.styles.as_slice().contains(style)))
        .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn proposal_parts_accept_reject_and_task_open() {
    for proposer in [c::Proposer::Task(f::INBOX_TASK), c::Proposer::Party(73)] {
        let p = proposal(proposer);
        let object = c::ObjectKey::Proposal(p.key);
        let root = at_first(kinds(&[proposal_row(p)]));
        let mut view = f::browser_page_view(&root);
        assert!(has(&view, b"a proposal always waits for whoever may accept it"));
        ordered(&view);
        assert_eq!(
            styled(&view, look::FLOW_Q).name.as_deref(),
            Some(b"Accept how temper will run your work? The agent follows this plan.".as_slice())
        );
        assert!(has(&view, b"Funding"));
        assert_eq!(styled(&view, look::RECOMMENDED).name.as_deref(), Some(b"Accept".as_slice()));
        assert!(!main(&view).iter().any(|n| n.styles.as_slice().contains(&look::REC)));
        for (name, act) in [(b"Accept".as_slice(), c::ActKind::Accept), (b"Reject", c::ActKind::Reject)] {
            assert_eq!(press(&mut view, name), d::Action::Pages(pages::Act::Decide { object, revision: None, act }));
        }
        let reject = main(&view)
            .iter()
            .position(|n| n.role == Role::Disclosure && n.name.as_deref() == Some(b"Reject with reason"))
            .unwrap();
        assert!(
            super::inbox::subtree(view.tree(), super::inbox::styled(view.tree(), look::ASK_CHOICES))
                .iter()
                .any(|n| n.role == Role::TextArea)
        );
        assert!(main(&view)[reject..].iter().any(|n| n.role == Role::TextArea && n.name.as_deref() == Some(b"Reason")));
        assert_eq!(
            f::find(view.tree(), Role::Button, b"Open").is_some(),
            match proposer {
                c::Proposer::Task(_) => true,
                c::Proposer::Party(_) => false,
            }
        );
        assert!(f::find(view.tree(), Role::Button, b"Later").is_none());
    }
}

#[test]
fn proposal_short_stops_at_sentence_or_first_line_and_batch_uses_heading() {
    for (reason, expected) in
        [("First. Second.", "First."), ("First line\nSecond. More", "First line"), ("Whole reason", "Whole reason")]
    {
        let mut p = proposal(c::Proposer::Task(9));
        p.reason = words(reason);
        let root = at_first(kinds(&[proposal_row(p)]));
        let needs::Need::Card(card) =
            root.pages().needs().shown(root.pages().inbox().unwrap(), root.forge().approvals()).unwrap()
        else {
            panic!("inbox card")
        };
        assert_eq!(crate::pages::ask::read(card, &f::words(), c::Budgets::On).short.as_ref(), expected.as_bytes());
    }
    let mut p = proposal(c::Proposer::Task(9));
    p.reason = words("");
    let heading = match &mut p.action {
        c::ProposalAction::Batch(tasks) => {
            tasks.get_mut(0).unwrap().spec.specification.words =
                words("Run the work. Keep its checks\nIts full specification.");
            "Run the work. Keep its checks"
        }
        c::ProposalAction::Settings(_)
        | c::ProposalAction::Effect { .. }
        | c::ProposalAction::ProcedureEffect { .. }
        | c::ProposalAction::Amend { .. }
        | c::ProposalAction::Widen { .. }
        | c::ProposalAction::Release { .. } => panic!("batch fixture"),
    };
    assert_eq!(
        styled(&f::browser_page_view(&at_first(kinds(&[proposal_row(p)]))), look::FLOW_Q).name.as_deref(),
        Some(heading.as_bytes())
    );
}

#[test]
fn a_proposal_s_question_line_leaves_off_a_heading_s_marks() {
    for (reason, expected) in [
        ("## temper enforces\nNo direct pushes.", Some("temper enforces")),
        ("##\nNo direct pushes. More.", Some("No direct pushes.")),
        ("##\n###", None),
        ("  \n## temper enforces", Some("temper enforces")),
        ("#hashtag stays", Some("#hashtag stays")),
    ] {
        let mut p = proposal(c::Proposer::Task(9));
        p.reason = words(reason);
        let root = at_first(kinds(&[proposal_row(p)]));
        let needs::Need::Card(card) =
            root.pages().needs().shown(root.pages().inbox().unwrap(), root.forge().approvals()).unwrap()
        else {
            panic!("inbox card")
        };
        let asked = crate::pages::ask::read(card, &f::words(), c::Budgets::On);
        assert_eq!(asked.short.as_ref(), expected.map_or(asked.title.as_ref(), str::as_bytes), "{reason}");
        assert_eq!(styled(&f::browser_page_view(&root), look::FLOW_Q).name.as_deref(), Some(asked.short.as_ref()));
    }
}

#[test]
fn dependency_hold_question_names_the_dependency_and_its_ending() {
    for (ending, named, expected) in [
        (
            Some(c::ChipEnding::Failed(words("Checks failed"))),
            true,
            "S6 is held: S5, which it waits on, failed. Drop or replace that dependency, then release it.",
        ),
        (
            Some(c::ChipEnding::Cancelled {
                reason: words("Closed"),
                result: None,
                by: c::Requester::Person(73),
                at: Wall::EPOCH,
            }),
            true,
            "S6 is held: S5, which it waits on, was closed. Drop or replace that dependency, then release it.",
        ),
        (None, true, "S6 is held: S5, which it waits on, ended. Drop or replace that dependency, then release it."),
        (
            None,
            false,
            "S6 is held: task 5, which it waits on, ended. Drop or replace that dependency, then release it.",
        ),
    ] {
        let mut held = held(Some(c::HoldCategory::Dependency { task: 5 }));
        held.task.chip.title = words("S6 patch journal");
        held.task.dependencies.clear();
        if named {
            let mut chip = held.task.chip.clone();
            chip.task = 5;
            chip.title = words("S5 journal records");
            chip.details.details.ending = ending;
            held.task.dependencies.push(c::TaskLink::Retained { chip, at: None }).unwrap();
        }
        let root = at_first(kinds(&[held_row(held)]));
        assert_eq!(styled(&f::browser_page_view(&root), look::FLOW_Q).name.as_deref(), Some(expected.as_bytes()));
        assert!(has(&f::page_view(&root), expected.as_bytes()));
    }
}

#[test]
fn held_parts_release_leave_held_and_missing_hold() {
    for reason in [Some(c::HoldCategory::Stalled), None] {
        let h = held(reason);
        let object = c::ObjectKey::Escalation(h.task.chip.task);
        let revision = h.task.hold.as_ref().map(|hold| hold.revision());
        let root = at_first(kinds(&[held_row(h)]));
        let mut view = f::browser_page_view(&root);
        ordered(&view);
        assert_eq!(
            styled(&view, look::FLOW_Q).name.as_deref(),
            Some(if reason.is_some() { b"It stopped making progress.".as_slice() } else { b"This task is stuck." })
        );
        assert!(has(&view, b"Both halves of the store task run."));
        assert_eq!(has(&view, b"It stopped making progress."), reason.is_some());
        assert!(!has(&view, b"The Ready page waits"));
        assert!(skein_lib::bytes::find(styled(&view, look::NEED_KIND).name.as_ref().unwrap(), b"stuck").is_some());
        assert_eq!(styled(&view, look::RECOMMENDED).name.as_deref(), Some(b"Release".as_slice()));
        assert!(f::find(view.tree(), Role::Disclosure, b"Leave it").is_some());
        for (name, act) in [(b"Release".as_slice(), c::ActKind::Release), (b"Leave it", c::ActKind::LeaveHeld)] {
            assert_eq!(press(&mut view, name), d::Action::Pages(pages::Act::Decide { object, revision, act }));
        }
        assert_eq!(
            press(&mut view, b"Open"),
            d::Action::Pages(pages::Act::Go { address: Address::Task { task: f::INBOX_TASK } })
        );
    }
}

fn held_job_root() -> d::Domain {
    let mut job = held(Some(c::HoldCategory::Failures { class: c::HoldFailure::Run }));
    job.task.chip.executor = c::ChipExecutor::Job { kind: MERGE_JOB };
    job.task.chip.title = words("");
    job.task.spec.specification.words = words("");
    kinds(&[held_row(job)])
}

#[test]
fn needs_yous_open_held_job_card_links_its_output() {
    let root = at_first(held_job_root());
    for (mut view, card_style, from_style) in [
        (f::browser_page_view(&root), look::NEED_BODY, look::NEED_FACT_WIDE),
        (f::page_view(&root), look::CARD, look::META),
    ] {
        let tree = view.tree();
        let link = last_child(tree, super::inbox::styled(tree, card_style));
        assert_eq!((link.role, link.name.as_deref()), (Role::Link, Some(ITS_OUTPUT)));
        let id = link.id;
        let from = super::inbox::subtree(tree, super::inbox::styled(tree, from_style));
        assert!(skein_lib::bytes::find(&f::nodes_text(from), MERGE_TITLE).is_some());
        assert_eq!(crate::act(&mut view, id, Act::Press), Some(go_to_task(f::INBOX_TASK)));
    }
}

#[test]
fn homes_held_job_card_links_its_output() {
    let root = held_job_root();
    for words in [f::browser_words(), f::words()] {
        let (tree, bindings) = home_card(&root, &words);
        let link = last_child(&tree, super::inbox::styled(&tree, look::NEED_CARD));
        assert_eq!((link.role, link.name.as_deref()), (Role::Link, Some(ITS_OUTPUT)));
        let from = super::inbox::subtree(&tree, super::inbox::styled(&tree, look::NEED_FROM));
        assert!(from.iter().any(|node| node.role == Role::Link && node.name.as_deref() == Some(MERGE_TITLE)));
        assert_eq!(bindings.decode(link.binding.unwrap().token, Act::Press), Some(go_to_task(f::INBOX_TASK)));
    }
}

#[test]
fn a_held_agents_card_has_no_output_link() {
    let root = at_first(kinds(&[held_row(held(Some(c::HoldCategory::Stalled)))]));
    for view in [f::browser_page_view(&root), f::page_view(&root)] {
        assert_eq!(f::find(view.tree(), Role::Link, ITS_OUTPUT), None);
    }
    for words in [f::browser_words(), f::words()] {
        let (tree, _) = home_card(&root, &words);
        assert_eq!(f::find(&tree, Role::Link, ITS_OUTPUT), None);
    }
}

#[test]
fn a_need_checks_an_unknown_outcome_before_offering_to_repeat_it() {
    let mut escalation = held(Some(c::HoldCategory::Uncertain { entry: 87 }));
    let hold = escalation.task.hold.as_mut().unwrap();
    hold.words = Some(words(
        "Effect entry 87 may or may not have happened on its system: the forge lost the reply. The request was to close the branch; resolve this reason, then task release 9 --hold 3. Held since 2026-12-06T00:41Z. Look at the system, then release it, making the effect again or not.",
    ));
    hold.account = Some(c::Part {
        connector: temper_client_protocol_wire::FORGE,
        kind: c::PartKind::Hold,
        key: c::PartKey::Number(escalation.task.chip.task),
    });
    let object = c::ObjectKey::Escalation(escalation.task.chip.task);
    let revision = Some(hold.revision());
    let uncertain = Some(c::Effect::Release(c::ReleaseEffect::Uncertain));
    for (admission, effect, can_choose) in [
        (c::Admission::Allowed, None, false),
        (c::Admission::Refused(c::Refusal::NotOffered), uncertain, false),
        (c::Admission::Allowed, uncertain, true),
    ] {
        let allowed = admission == c::Admission::Allowed;
        escalation.acts = List::from_boxed(Box::new([c::Offered { act: c::ActKind::Release, admission, effect }]));
        let root = at_first(kinds(&[held_row(escalation.clone())]));
        let mut view = f::browser_page_view(&root);
        let heading = b"The forge lost the reply.";
        assert_eq!(styled(&view, look::FLOW_Q).name.as_deref(), Some(heading.as_slice()));
        let context = f::nodes_text(card_part(&view, look::ASK_CONTEXT));
        assert!(skein_lib::bytes::find(&context, b"It stopped at entry 87 on the forge.").is_some());
        assert!(skein_lib::bytes::find(&context, b"The request was to close the branch").is_some());
        assert!(
            skein_lib::bytes::find(&context, b"Check what happened on the system before releasing this task.")
                .is_some()
        );
        let repeat = b"Release lets you choose whether to repeat the step.";
        assert_eq!(skein_lib::bytes::find(&context, repeat).is_some(), can_choose);
        for hidden in [heading.as_slice(), b"Effect entry", b"Held since", b"task release", b"--hold"] {
            assert!(skein_lib::bytes::find(&context, hidden).is_none(), "{hidden:?}");
        }
        assert_eq!(f::find(view.tree(), Role::Button, b"Release").is_some(), allowed);
        if allowed {
            assert_eq!(
                press(&mut view, b"Release"),
                d::Action::Pages(pages::Act::Decide { object, revision, act: c::ActKind::Release })
            );
        }
    }
}

#[test]
fn held_and_funds_cards_keep_the_question_words_and_acts_without_raw_hold_facts() {
    for (reason, question) in [
        (c::HoldCategory::EffectFailed, "One of its steps failed and won't be retried on its own."),
        (c::HoldCategory::Budget, "31 of 40 used."),
    ] {
        let mut held = held(Some(reason));
        held.task.chip.title = words("Release the runner");
        held.task.spec.specification.words = words("Release the runner\nIt waits on CI.");
        held.task.spec.specification.parameters = List::from_boxed(Box::new([
            c::ParameterDocument::Number { name: 1, value: 2 },
            c::ParameterDocument::Number { name: 2, value: 6765 },
        ]));
        let facts = held.task.hold.as_mut().unwrap();
        facts.words = Some(words(
            "An effect failed for good at entry 31. Held since 2026-12-06T00:41Z. Release it for its executor to decide afresh.",
        ));
        facts.source = Some(c::Part {
            connector: temper_client_protocol_wire::FORGE,
            kind: c::PartKind::Outbox,
            key: c::PartKey::Number(31),
        });
        let root = kinds(&[held_row(held)]);
        let list = f::browser_page_view(&root);
        let row_question = if reason == c::HoldCategory::Budget { "31 of 40 used" } else { question };
        assert_eq!(styled(&list, look::NEED_ROW_TITLE).name.as_deref(), Some(row_question.as_bytes()));
        let root = at_first(root);
        for (view, browser) in [(f::browser_page_view(&root), true), (f::page_view(&root), false)] {
            let card = super::inbox::subtree(
                view.tree(),
                super::inbox::styled(view.tree(), if browser { look::NEED_BOX } else { look::CARD }),
            );
            let drawn = f::nodes_text(card);
            for hidden in [
                b"Parameter 1".as_slice(),
                b"Parameter 2",
                b"task release",
                b"task cancel",
                b"Hold revision",
                b"Held since",
                b"executor",
                b"An effect failed for good",
            ] {
                assert!(skein_lib::bytes::find(&drawn, hidden).is_none(), "{hidden:?}");
            }
            assert!(skein_lib::bytes::find(&drawn, b"It waits on CI.").is_some());
            let q = card.iter().position(|n| n.name.as_deref() == Some(question.as_bytes())).unwrap();
            let body = card
                .iter()
                .position(|n| n.text.iter().any(|run| skein_lib::bytes::find(&run.text, b"It waits on CI.").is_some()))
                .unwrap();
            let release =
                card.iter().position(|n| n.role == Role::Button && n.name.as_deref() == Some(b"Release")).unwrap();
            assert!(q < body && body < release);
            assert!(card.iter().any(|n| n.role == (if browser { Role::Disclosure } else { Role::Button })
                && n.name.as_deref() == Some(b"Leave it")));
            if browser {
                assert_eq!(styled(&view, look::FLOW_Q).name.as_deref(), Some(question.as_bytes()));
                assert!(skein_lib::bytes::find(&drawn, b"Asked").is_some());
                if reason == c::HoldCategory::EffectFailed {
                    assert!(skein_lib::bytes::find(&drawn, b"It stopped at entry 31 on the forge.").is_some());
                    assert!(
                        skein_lib::bytes::find(&drawn, b"Release lets the task continue and decide how to proceed.")
                            .is_some()
                    );
                }
                let from = card_part(&view, look::NEED_FACT_WIDE);
                assert!(skein_lib::bytes::find(&f::nodes_text(from), b"Release the runner").is_some());
                let context = super::inbox::subtree(view.tree(), super::inbox::styled(view.tree(), look::ASK_CONTEXT));
                assert!(skein_lib::bytes::find(&f::nodes_text(context), b"Release the runner").is_none());
                assert_eq!(
                    drawn.windows(b"Release the runner".len()).filter(|s| *s == b"Release the runner").count(),
                    1
                );
            } else {
                assert!(card.iter().any(
                    |n| n.role == (Role::Heading { level: 3 }) && n.name.as_deref() == Some(b"Release the runner")
                ));
            }
            assert_eq!(
                skein_lib::bytes::find(&drawn, b"If a proposal for more budget is waiting").is_some(),
                reason == c::HoldCategory::Budget
            );
        }
    }
}

#[test]
fn a_person_question_keeps_words_past_its_title_but_keeps_the_title_for_a_task_requester() {
    for (requester, question_shown) in [(c::Requester::Person(73), false), (c::Requester::Task(42), true)] {
        let root = at_first(word_person("Release the runner\nIt waits on CI.", false, false, requester));
        let view = f::browser_page_view(&root);
        assert_eq!(
            styled(&view, look::FLOW_Q).name.as_deref(),
            Some(if question_shown {
                b"Release the runner\nIt waits on CI.".as_slice()
            } else {
                b"Release the runner"
            })
        );
        assert!(has(&view, b"It waits on CI."));
        if question_shown {
            assert!(f::find(view.tree(), Role::Link, b"Task 42").is_some());
            assert!(
                skein_lib::bytes::find(styled(&view, look::FLOW_Q).name.as_ref().unwrap(), b"Release the runner")
                    .is_some()
            );
        } else {
            assert!(f::find(view.tree(), Role::Link, b"Release the runner").is_some());
            let context = super::inbox::subtree(view.tree(), super::inbox::styled(view.tree(), look::ASK_CONTEXT));
            assert!(skein_lib::bytes::find(&f::nodes_text(context), b"Release the runner").is_none());
        }
    }
}

#[test]
fn closed_held_rows_show_the_sentence_and_person_rows_only_the_from_line() {
    let mut h = held(Some(c::HoldCategory::Stalled));
    h.task.chip.title = words("Release the runner");
    let person = person();
    let root = kinds(&[
        proposal_row(proposal(c::Proposer::Task(9))),
        held_row(h),
        (
            c::ObjectKey::PersonTask(person.task.task),
            c::Read::PersonTask { task: person.task.task },
            c::ReadValue::PersonTask(Box::new(person)),
        ),
    ]);
    let view = f::browser_page_view(&root);
    let rows: Vec<_> = view
        .tree()
        .nodes()
        .iter()
        .enumerate()
        .filter(|(_, n)| n.styles.as_slice().contains(&look::NEED_ROW))
        .map(|(at, _)| super::inbox::subtree(view.tree(), at))
        .collect();
    assert_eq!(rows.len(), 3);
    let held = f::nodes_text(rows[1]);
    assert!(skein_lib::bytes::find(&held, b"It stopped making progress.").is_some());
    assert_eq!(held.windows(b"Release the runner".len()).filter(|s| *s == b"Release the runner").count(), 1);
    assert!(!rows[2].iter().any(|n| n.styles.as_slice().contains(&look::ASK_QUESTION)));
    let person = f::nodes_text(rows[2]);
    assert_eq!(person.windows(b"Review the plan".len()).filter(|s| *s == b"Review the plan").count(), 1);
}

#[test]
fn funds_use_budget_reason_plain_numbers_and_held_acts() {
    for reason in
        [c::HoldCategory::Budget, c::HoldCategory::Exceeded(c::Exceeded { bound: c::Bound::Reasoning, value: 2048 })]
    {
        let root = at_first(kinds(&[held_row(held(Some(reason)))]));
        let view = f::browser_page_view(&root);
        let funds = reason == c::HoldCategory::Budget;
        assert!(has(
            &view,
            if funds { b"money past a budget always waits for you" } else { b"It can't go on until you decide." }
        ));
        assert_eq!(
            styled(&view, look::FLOW_Q).name.as_deref(),
            Some(if funds { b"31 of 40 used.".as_slice() } else { b"The Ready page waits for this decision." })
        );
        assert_eq!(
            skein_lib::bytes::find(styled(&view, look::NEED_KIND).name.as_ref().unwrap(), b"funds").is_some(),
            funds
        );
        assert!(f::find(view.tree(), Role::Button, b"Release").is_some());
        assert!(f::find(view.tree(), Role::Button, b"Leave it").is_some());
        assert!(!has(&view, b"$"));
        assert!(f::find(view.tree(), Role::Button, b"Add $10").is_none());
    }
}

#[test]
fn a_budget_escalation_is_an_ordinary_hold_when_budgets_are_off() {
    let mut escalation = held(Some(c::HoldCategory::Budget));
    escalation.task.spec.specification.words = words("first-run-projects\nBoth halves of the store task run.");
    let mut root = at_first(kinds(&[held_row(escalation)]));
    for (budgets, question, funds) in
        [(c::Budgets::On, b"31 of 40 used.".as_slice(), true), (c::Budgets::Off, b"This task is stuck.", false)]
    {
        f::set_fixture_budgets(&mut root, budgets);
        for view in [f::page_view(&root), f::browser_page_view(&root)] {
            assert!(has(&view, question));
            for fact in [
                b"31 of 40 used.".as_slice(),
                b"money past a budget always waits for you",
                b"If a proposal for more budget is waiting",
            ] {
                assert_eq!(has(&view, fact), funds, "{fact:?}");
            }
            assert!(!has(&view, b"The Ready page waits for this decision."));
            assert!(has(&view, b"Both halves of the store task run."));
            assert!(f::find(view.tree(), Role::Button, b"Release").is_some());
            assert!(
                f::find(view.tree(), Role::Button, b"Leave it").is_some()
                    || f::find(view.tree(), Role::Disclosure, b"Leave it").is_some()
            );
        }
    }
}

#[test]
fn person_spec_and_plain_acts() {
    let person = person();
    let object = c::ObjectKey::PersonTask(person.task.task);
    let root = at_first(kinds(&[(
        object,
        c::Read::PersonTask { task: person.task.task },
        c::ReadValue::PersonTask(Box::new(person)),
    )]));
    let mut view = f::browser_page_view(&root);
    ordered(&view);
    assert_eq!(styled(&view, look::FLOW_Q).name.as_deref(), Some(b"Review the plan".as_slice()));
    assert!(has(&view, b"Read the proposed plan and record your review."));
    assert!(!main(&view).iter().any(|n| n.styles.as_slice().contains(&look::RECOMMENDED)));
    for (name, act) in [(b"Take".as_slice(), c::ActKind::Take), (b"Hand back", c::ActKind::HandBack)] {
        assert_eq!(
            press(&mut view, name),
            d::Action::Pages(pages::Act::Decide { object, revision: Some(c::Revision { value: 3 }), act })
        );
    }
    assert!(f::find(view.tree(), Role::Button, b"Open").is_some());
    assert!(f::find(view.tree(), Role::Button, b"Later").is_none());
}

#[test]
fn mixed_kinds_keep_each_short_and_later_order() {
    let p = proposal(c::Proposer::Task(9));
    let mut p = p;
    p.reason = words("Accept the plan. More context.");
    let mut h = held(Some(c::HoldCategory::Stalled));
    h.task.chip.task = 10;
    let mut funds = held(Some(c::HoldCategory::Budget));
    funds.task.chip.task = 11;
    let mut person = person();
    person.task.task = 12;
    let rows = [
        proposal_row(p),
        held_row(h),
        held_row(funds),
        (c::ObjectKey::PersonTask(12), c::Read::PersonTask { task: 12 }, c::ReadValue::PersonTask(Box::new(person))),
    ];
    let mut root = kinds(&rows);
    let expectations = ["Accept the plan.", "It stopped making progress.", "31 of 40 used", "Review the plan"];
    for (row, short) in rows.iter().zip(expectations) {
        let needs::Need::Card(card) =
            root.pages().needs().shown(root.pages().inbox().unwrap(), root.forge().approvals()).unwrap()
        else {
            panic!("inbox card")
        };
        assert_eq!(crate::pages::ask::read(card, &f::words(), c::Budgets::On).short.as_ref(), short.as_bytes());
        let view = f::browser_page_view(&root);
        assert!(!has(&view, b"Next:"));
        act(&mut root, needs::Act::Later { object: row.0 });
    }
}

fn page_act(root: &mut d::Domain, action: pages::Act, out: &mut Queue<d::Request>) {
    event(root, Event::Act { action: d::Action::Pages(action) }, out);
}

#[test]
fn deciding_reasons_keep_their_value_and_confirmation_over_the_page() {
    let p = proposal_row(proposal(c::Proposer::Task(9)));
    let h = held_row(held(Some(c::HoldCategory::Stalled)));
    for (row, name, act_kind, dialog) in [
        (&p, b"Reject".as_slice(), c::ActKind::Reject, Some(b"Reject this proposal?".as_slice())),
        (&p, b"Accept", c::ActKind::Accept, Some(b"Accept this proposal?".as_slice())),
        (&h, b"Leave it", c::ActKind::LeaveHeld, None),
        (&h, b"Release", c::ActKind::Release, Some(b"Release this task?".as_slice())),
    ] {
        let mut root = kinds(core::slice::from_ref(row));
        open_first(&mut root);
        let mut view = f::browser_page_view(&root);
        let mut out = Queue::uncapped();
        if act_kind == c::ActKind::Reject || act_kind == c::ActKind::LeaveHeld {
            let textarea = f::find(view.tree(), Role::TextArea, b"Reason").unwrap();
            let input =
                crate::act(&mut view, textarea, Act::Input { value: b"Keep the current plan".as_slice().into() })
                    .unwrap();
            event(&mut root, Event::Act { action: input }, &mut out);
            let view = f::browser_page_view(&root);
            let reason = main(&view).iter().find(|n| n.role == Role::TextArea).unwrap();
            assert_eq!(reason.value.as_ref().unwrap().text.as_ref(), b"Keep the current plan");
        }
        let action = press(&mut view, name);
        event(&mut root, Event::Act { action }, &mut out);
        let view = f::browser_page_view(&root);
        assert!(
            f::find(view.tree(), Role::Heading { level: 1 }, styled(&view, look::FLOW_Q).name.as_ref().unwrap())
                .is_some()
        );
        if let Some(dialog) = dialog {
            assert!(f::find(view.tree(), Role::Dialog, dialog).is_some());
            assert!(root.pages().inbox().unwrap().cards.get(0).unwrap().key.is_none());
            page_act(&mut root, pages::Act::Confirm, &mut out);
        }
        let card = root.pages().inbox().unwrap().cards.get(0).unwrap();
        assert!(card.key.is_some());
        assert!(!root.pages().needs().held(needs::Subject::Object(row.0)));
        assert!(root.pages().needs().answered(f::NOW, needs::ANSWERED_ON_NEEDS, None).is_empty());
    }
}

#[test]
fn sent_cards_replace_all_acts_with_progress_and_the_returned_outcome() {
    let p = proposal_row(proposal(c::Proposer::Task(9)));
    let mut root = kinds(core::slice::from_ref(&p));
    open_first(&mut root);
    let mut view = f::browser_page_view(&root);
    let action = press(&mut view, b"Accept");
    let mut out = Queue::uncapped();
    event(&mut root, Event::Act { action }, &mut out);
    page_act(&mut root, pages::Act::Confirm, &mut out);
    page_act(&mut root, pages::Act::Cancel, &mut out);
    let view = f::browser_page_view(&root);
    for name in [b"Accept".as_slice(), b"Reject", b"Open", b"Later", b"Undo"] {
        assert!(f::find(view.tree(), Role::Button, name).is_none());
    }
    event(&mut root, Event::Client { event: jig_client::Event::Stored }, &mut out);
    let attempt = out
        .iter()
        .find_map(|request| {
            if let d::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { attempt, .. } },
            } = request
            {
                Some(*attempt)
            } else {
                None
            }
        })
        .expect("decision sends without the question hold");
    let view = f::browser_page_view(&root);
    assert!(main(&view).iter().any(|n| n.role == Role::Status));
    event(
        &mut root,
        Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Answer {
                    attempt,
                    envelope: skein_lib::RequestEnvelope::Final,
                    why: None,
                    answer: Some(jig_client::Answered::Jig(c::Answer::Refused {
                        refusal: c::Refusal::NotOffered,
                        at: None,
                    })),
                },
            },
        },
        &mut out,
    );
    let view = f::browser_page_view(&root);
    assert!(has(&view, b"This act is not offered"));
    for name in [b"Accept".as_slice(), b"Reject", b"Open", b"Later", b"Undo"] {
        assert!(f::find(view.tree(), Role::Button, name).is_none());
    }
    assert!(!main(&view).iter().any(|n| n.styles.as_slice().contains(&look::DECISION_ROW)));
    assert!(root.pages().needs().answered(f::NOW, needs::ANSWERED_ON_NEEDS, None).is_empty());
}

#[test]
fn a_refresh_of_the_same_rows_leaves_the_tree_unchanged() {
    for filter in [Filter::ALL, Filter { project: Some(f::PROJECT), ..Filter::ALL }] {
        let (mut root, watch, decided) = fixture_watched(QUESTION, false, 1, false, filter, None);
        deliver_asked(&mut root, decided, None);
        open_first(&mut root);
        let mut view = f::browser_page_view(&root);
        let before = stable_nodes(view.tree());
        let choice = f::find(view.tree(), Role::Button, b"In temper serve").unwrap();
        let action =
            Some(expected(needs::Act::Choose { object: object(1), words: b"In temper serve".as_slice().into() }));
        let mut entries = List::with_capacity(1);
        entries.push(documents::entry(object(1), f::PROJECT, 1, Wall::EPOCH, None)).unwrap();
        event(
            &mut root,
            Event::Client {
                event: jig_client::Event::Up {
                    up: jig_client::Up::Watched {
                        watch,
                        event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(documents::inbox(
                            entries,
                            1,
                            c::Count { value: 0, limited: false },
                            0,
                            false,
                        )))),
                    },
                },
            },
            &mut Queue::uncapped(),
        );
        let mut patches = Queue::uncapped();
        crate::build(&mut view, &root, f::NOW, &mut patches);
        assert!(stable_nodes(view.tree()) == before, "same elements and content during refresh at {filter:?}");
        assert_eq!(f::find(view.tree(), Role::Button, b"In temper serve"), Some(choice));
        assert_eq!(crate::act(&mut view, choice, Act::Press), action);
    }
}

fn stable_nodes(tree: &skein_ui::Tree) -> Vec<skein_ui::Node> {
    let mut nodes = tree.nodes().to_vec();
    // Binding tokens and input write revisions are renewed on every build.
    for node in &mut nodes {
        for binding in [&mut node.binding, &mut node.link].into_iter().flatten() {
            binding.token = skein_lib::Token::new(0);
        }
        if let Some(value) = &mut node.value {
            value.written = 0;
        }
    }
    nodes
}

#[test]
fn needs_keeps_its_count_and_cards_through_a_busy_refresh_in_both_shells() {
    let filter = Filter { project: Some(f::PROJECT), ..Filter::ALL };
    let (mut root, watch, decided) = fixture_watched(QUESTION, false, 4, false, filter, None);
    deliver_asked(&mut root, decided, None);
    let cards = root.pages().inbox().unwrap().cards.len();
    let mut page = f::ReadPage {
        root,
        inbox: Some(watch),
        standing_inbox: None,
        me: None,
        chats: None,
        approvals: None,
        dismissals: None,
        deployment: None,
        out: Queue::uncapped(),
        reads: List::uncapped(),
    };
    for stage in 0_u32..3 {
        if stage == 1 {
            page.refresh_inbox();
            let read = super::home::needs_section(&page, c::InboxReadGroup::Needs);
            page.answer(read, c::ReadResult::None(c::ReadNone::Busy));
            page.sections(false);
        } else if stage == 2 {
            page.refresh_inbox();
            super::home::answer_needs(&mut page, 4, None);
            page.sections(false);
        }
        for browser in [false, true] {
            let view = if browser { f::browser_page_view(&page.root) } else { f::page_view(&page.root) };
            let text = f::main_text(view.tree());
            assert!(
                skein_lib::bytes::find(&text, if browser { b"Four things need you." } else { b"Needs you" }).is_some(),
                "stage={stage} browser={browser}: {}",
                core::str::from_utf8(&text).unwrap()
            );

            assert_eq!(page.root.pages().inbox().unwrap().rows.len(), 4);
            assert_eq!(page.root.pages().inbox().unwrap().cards.len(), cards);
            let printed = super::home::printed(&view);
            assert!(skein_lib::bytes::find(&printed, b"4+").is_none());
            assert!(
                skein_lib::bytes::find(&printed, if browser { b"Four things need you." } else { b"Needs you 4" })
                    .is_some()
            );
        }
    }
}

fn empty_column(root: &d::Domain) {
    let view = f::browser_page_view(root);
    assert!(f::find(view.tree(), Role::Heading { level: 1 }, b"Nothing needs you.").is_none());
    let index = super::inbox::styled(view.tree(), look::NEEDS);
    assert_eq!(view.tree().nodes()[index].size, 1, "unanswered column has no content");
}

#[test]
fn behind_with_unanswered_reads_needs_claims_no_empty() {
    let mut page = f::ReadPage::new(Address::Inbox { filter: Filter::ALL });
    page.drop_inbox();
    assert!(f::find(f::browser_page_view(&page.root).tree(), Role::Status, b"Behind").is_some());
    empty_column(&page.root);
}

#[test]
fn lost_section_reads_are_no_answer() {
    let mut page = f::ReadPage::new(Address::Inbox { filter: Filter { project: Some(f::PROJECT), ..Filter::ALL } });
    page.refresh_inbox();
    page.sections(true);
    empty_column(&page.root);
}

#[test]
fn a_known_empty_stays_through_a_refresh() {
    let mut page = f::ReadPage::new(Address::Inbox { filter: Filter { project: Some(f::PROJECT), ..Filter::ALL } });
    page.refresh_inbox();
    page.sections(false);
    page.refresh_inbox();
    assert!(!page.root.pages().inbox().unwrap().delivered(page.root.client()));
    assert!(
        f::find(f::browser_page_view(&page.root).tree(), Role::Heading { level: 1 }, b"Nothing needs you.").is_some()
    );
}

#[test]
fn approval_size_is_one_plain_chip_after_context_before_acts_or_nothing() {
    for (size, words, files) in size_cases() {
        let row = d::forge::approvals::Row { size, ..approval_row() };
        let mut root = kinds(&[]);
        approvals(&mut root, core::slice::from_ref(&row), 0);
        open(&mut root, c::ObjectKey::Task(row.task));
        let mut view = f::browser_page_view(&root);
        check_size(view.tree(), words, files);
        let nodes = view.tree().nodes();
        let context = nodes.iter().rposition(|n| n.styles.as_slice().contains(&look::ASK_CONTEXT)).unwrap();
        let after = context + usize::try_from(nodes[context].size).unwrap();
        let choices = nodes.iter().position(|n| n.styles.as_slice().contains(&look::ASK_CHOICES)).unwrap();
        if size.is_some() {
            assert!(nodes[after].styles.as_slice().contains(&look::CHIPS));
            assert_eq!(after + usize::try_from(nodes[after].size).unwrap(), choices);
        } else {
            assert_eq!(after, choices, "no placeholder without a size");
        }
        assert_eq!(
            nodes[context].name.as_deref(),
            Some(b"This project's landing rule 1 asks for one approval by a maintainer.".as_slice())
        );
        assert!(f::find(view.tree(), Role::Link, "Review on Forgejo ↗".as_bytes()).is_some());
        assert_eq!(
            press(&mut view, b"Open"),
            d::Action::Pages(pages::Act::Go { address: Address::Task { task: row.task } })
        );
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the approval table holds the rule, eligibility, address and ordered card parts together"
)]
fn approval_parts_say_the_rule_and_offer_the_review_where_it_counts() {
    use d::forge::{approvals::Yours, forges::Kind};
    let rule = "This project's landing rule 1 asks for one approval by a maintainer.";
    for (kind, scope, rule_number, role, required, counted, sets, whole, yours, address, expected) in [
        (
            Kind::Forgejo,
            1,
            1,
            1,
            1,
            0,
            [(1, "vsr's protocol core")].as_slice(),
            true,
            Yours::Counts,
            "https://forge.example/files",
            [rule, "Signs off changes to vsr's protocol core."].as_slice(),
        ),
        (
            Kind::GitHub,
            0,
            2,
            0,
            2,
            1,
            [].as_slice(),
            true,
            Yours::Counts,
            "https://github.com/work/hello/pull/24/files",
            &["The deployment's landing rule 2 asks for 2 approvals by owners.", "1 of 2 signed: one other."],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            1,
            1,
            0,
            [(1, "A"), (3, "B")].as_slice(),
            false,
            Yours::Counts,
            "https://forge.example/files",
            &[
                rule,
                "Signs off changes to A and B.",
                "There are too many reviews to read them all, so one may already count.",
            ],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            1,
            1,
            0,
            [(1, "A")].as_slice(),
            true,
            Yours::NoAccount,
            "https://forge.example/files",
            &[
                rule,
                "Signs off changes to A.",
                "temper knows no Forgejo account of yours, so your review wouldn't count.",
            ],
        ),
        (
            Kind::GitHub,
            1,
            1,
            1,
            1,
            0,
            [].as_slice(),
            true,
            Yours::NoAccount,
            "https://github.com/files",
            &[rule, "temper knows no GitHub account of yours, so your review wouldn't count."],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            1,
            1,
            0,
            [].as_slice(),
            true,
            Yours::TooFew,
            "https://forge.example/files",
            &[
                rule,
                "Fewer people can approve it than the rule asks for, so it waits until the rule or the project's people change.",
            ],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            1,
            1,
            0,
            [].as_slice(),
            true,
            Yours::OtherRole,
            "https://forge.example/files",
            &[rule, "It waits for a review by a maintainer; yours wouldn't count."],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            2,
            1,
            0,
            [].as_slice(),
            true,
            Yours::Counts,
            "",
            &["This project's landing rule 1 asks for one approval by a member."],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            3,
            2,
            0,
            [].as_slice(),
            true,
            Yours::Counts,
            "javascript:alert(1)",
            &["This project's landing rule 1 asks for 2 approvals by observers."],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            8,
            1,
            0,
            [].as_slice(),
            true,
            Yours::OtherRole,
            "https://forge.example/files",
            &[
                "This project's landing rule 1 asks for one approval by someone with role 8.",
                "It waits for a review by someone with role 8; yours wouldn't count.",
            ],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            8,
            2,
            1,
            [].as_slice(),
            true,
            Yours::Counts,
            "https://forge.example/files",
            &["This project's landing rule 1 asks for 2 approvals by people with role 8.", "1 of 2 signed: one other."],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            1,
            1,
            0,
            [(1, "A"), (2, "B"), (3, "C")].as_slice(),
            true,
            Yours::Counts,
            "https://forge.example/files",
            &[rule, "Signs off changes to A, B and C."],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            1,
            1,
            0,
            [(4, "")].as_slice(),
            true,
            Yours::Counts,
            "https://forge.example/files",
            &[rule, "Signs off changes to path set 4."],
        ),
        (
            Kind::GitHub,
            1,
            1,
            1,
            1,
            0,
            [(1, "A")].as_slice(),
            true,
            Yours::Counts,
            "https://github.com/files",
            &[rule, "Signs off changes to A."],
        ),
        (
            Kind::Forgejo,
            1,
            1,
            1,
            1,
            0,
            [
                (1, "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
                (2, "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB"),
                (3, "CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC"),
                (4, "DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD"),
                (5, "EEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEE"),
                (6, "FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF"),
            ]
            .as_slice(),
            true,
            Yours::Counts,
            "https://forge.example/files",
            &[
                rule,
                "Signs off changes to AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA, BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB, CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC, DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD, EEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEE and FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF.",
            ],
        ),
    ] {
        let row = d::forge::approvals::Row {
            kind,
            scope,
            rule: rule_number,
            role,
            required,
            counted,
            sets: sets
                .iter()
                .map(|(number, name)| d::forge::approvals::ApprovalSet {
                    number: *number,
                    name: name.as_bytes().into(),
                })
                .collect(),
            whole,
            yours,
            address: address.as_bytes().into(),
            ..approval_row()
        };
        let mut root = kinds(&[]);
        approvals(&mut root, core::slice::from_ref(&row), 0);
        open(&mut root, c::ObjectKey::Task(row.task));
        let mut view = f::browser_page_view(&root);
        let (question, review) = match (kind, sets.is_empty()) {
            (Kind::Forgejo, true) => ("Approve A change on Forgejo", "Review on Forgejo ↗"),
            (Kind::Forgejo, false) => ("Approve A change on Forgejo", "Sign off on Forgejo ↗"),
            (Kind::GitHub, true) => ("Approve A change on GitHub", "Review on GitHub ↗"),
            (Kind::GitHub, false) => ("Approve A change on GitHub", "Sign off on GitHub ↗"),
        };
        let heading = f::find(view.tree(), Role::Heading { level: 1 }, question.as_bytes()).unwrap();
        assert!(view.tree().find(heading).unwrap().styles.as_slice().contains(&look::FLOW_Q));
        let context: Vec<_> = main(&view)
            .iter()
            .filter(|node| node.role == Role::Paragraph && node.styles.as_slice().contains(&look::ASK_CONTEXT))
            .map(|node| node.name.as_deref().unwrap())
            .collect();
        assert!(context.iter().all(|line| !String::from_utf8_lossy(line).contains("wait behind")));
        assert_eq!(context, expected.iter().map(|line| line.as_bytes()).collect::<Vec<_>>());
        let primary = f::find(view.tree(), Role::Link, review.as_bytes());
        if yours == Yours::Counts && skein_ui::markdown::safe_url(address.as_bytes()) {
            let node = view.tree().find(primary.expect("eligible safe review link")).unwrap();
            assert!(node.styles.as_slice().contains(&look::RECOMMENDED));
            assert_eq!(node.external.as_deref(), Some(address.as_bytes()));
        } else {
            assert!(primary.is_none(), "{yours:?}: no review that cannot count");
        }
        let prompts = crate::shared::need_prompts(&root, &f::browser_words());
        assert_eq!(prompts.len(), 1);
        match &prompts[0].act {
            crate::shared::NeedAct::Review { words, address: target } => {
                assert!(primary.is_some());
                assert_eq!(words.as_ref(), review.as_bytes());
                assert_eq!(target.as_ref(), address.as_bytes());
            }
            crate::shared::NeedAct::Web => assert!(primary.is_none()),
            crate::shared::NeedAct::Answer(_) => panic!("an approval is answered on the forge"),
        }
        assert_eq!(
            press(&mut view, b"Open"),
            d::Action::Pages(pages::Act::Go { address: Address::Task { task: row.task } })
        );
        assert!(f::find(view.tree(), Role::Button, b"Later").is_none());
        if let Some(primary) = primary {
            let open = f::find(view.tree(), Role::Button, b"Open").unwrap();
            let nodes = main(&view);
            assert!(
                nodes.iter().position(|n| n.id == primary).unwrap() < nodes.iter().position(|n| n.id == open).unwrap()
            );
        }
        detail(&view);
        assert!(has(&view, b"1 of 1"));
        assert!(!has(&view, b"The last one"));
    }
    let mut root = fixture(QUESTION, false, 1, false, Filter::ALL);
    let row = approval_row();
    approvals(&mut root, core::slice::from_ref(&row), 1);
    let mut view = f::browser_page_view(&root);
    assert_list(&view);
    assert!(has(&view, "Needs you · 2+".as_bytes()));
    assert!(!has(&view, b"Next:"));
    act(&mut root, needs::Act::Later { object: object(1) });
    f::build(&mut view, &root);
    assert!(has(&view, b"Approve A change on Forgejo"));
    act(&mut root, needs::Act::Later { object: c::ObjectKey::Task(row.task) });
    assert_eq!(root.pages().needs().needs(root.pages().inbox().unwrap(), root.forge().approvals()).len(), 2);
    let standing = root.pages().needs().needs(root.pages().inbox().unwrap(), root.forge().approvals());
    assert_eq!(standing.first().unwrap().object(), Some(object(1)));
    assert_eq!(standing.last().unwrap().object(), Some(c::ObjectKey::Task(row.task)));
    // A fresh question comes before the approval marked later, without changing its count.
    choose(&mut root, 1);
    f::build(&mut view, &root);
    assert_eq!(styled(&view, look::NEED_KIND).name.as_deref(), Some(b"approval".as_slice()));
    assert!(root.pages().needs().later(c::ObjectKey::Task(row.task)));
    let terminal = f::page_view(&root);
    assert!(!has(&terminal, b"an approval"));
    let mut sign_in = crate::forge_sign_in::Forges::new();
    sign_in.read("3 forgejo https://sign-in.example/root owned");
    let mut view = f::view_of(f::browser_words());
    view.forge_sign_in(sign_in);
    open(&mut root, c::ObjectKey::Task(row.task));
    f::build(&mut view, &root);
    let id = f::find(view.tree(), Role::Link, "Review on Forgejo ↗".as_bytes()).unwrap();
    assert_eq!(
        view.tree().external(id),
        Some(
            b"https://sign-in.example/root/user/oauth2/temper?redirect_to=%2Fwork%2Fhello%2Fpulls%2F24%2Ffiles"
                .as_slice()
        )
    );
}

#[test]
fn a_needs_question_has_a_reason_without_acts() {
    let root = at_first(f::needs::asked_root());
    let view = f::browser_page_view(&root);
    let facts = card_part(&view, look::TASKS_DETAIL_FACTS);
    assert!(facts.iter().any(|n| n.name.as_deref() == Some(b"Why you")));
    assert!(has(&view, b"it is an implementation choice, which asks you unless your dial is hands-off"));
    assert!(!has(&view, b"Reached you because"));
    assert!(facts.iter().all(|node| node.role != Role::Button));
    assert!(main(&view).iter().all(|node| {
        node.name.as_deref().is_none_or(|name| !name.starts_with(b"Stop asking") && name != b"Keep asking")
    }));
}
