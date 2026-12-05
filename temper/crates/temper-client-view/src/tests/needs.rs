//! Browser needs words, roles and acts (temper/docs/design/client/pages/README.md).
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary tests inspect semantic subtrees and actions"
)]
mod row_paging;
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
    pages::{self, needs},
};

pub(super) use super::fixtures::needs::{
    QUESTION, approval_row, approvals, check_size, decided_fixture, deliver_asked, event, fixture, fixture_role,
    fixture_title, fixture_watched, held, kinds, kinds_read, limits, object, offers, person, proposal, settings_owned,
    size_cases, words,
};

#[test]
fn group_open_card_adds_findings_but_keeps_question_controls_and_terminal_words() {
    for project in [Some(f::groups::PROJECT), None] {
        let root = f::groups::at(
            &[f::groups::QUESTION],
            &f::groups::bugs(),
            &[],
            false,
            Address::Inbox { filter: d::address::Filter { project, ..d::address::Filter::ALL } },
        );
        let mut view = super::home::group_view(&root, true);
        let tree = view.tree();
        let from = card_part(&view, look::NEED_FROM);
        let text = f::nodes_text(from);
        let expected = if project.is_none() {
            "Shop 3 bugs in temper · the oldest 1 d · Triager"
        } else {
            "3 bugs in temper · the oldest 1 d · Triager"
        };
        assert_eq!(text.as_ref(), expected.as_bytes());
        assert!(from.iter().any(|n| n.styles.as_slice().contains(&look::CHIP_HIGH)));
        let task = from.iter().find(|n| n.role == Role::Link).unwrap();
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
        let terminal = super::home::group_view(&root, false);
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
    let root = f::groups::standing_person(WORDS, &rows[..2]);
    let mut view = super::home::group_view(&root, true);
    let tree = view.tree();
    let from = card_part(&view, look::NEED_FROM);
    assert_eq!(f::nodes_text(from).as_ref(), "Shop 2 bugs in temper · the oldest 1 d · Standing triager".as_bytes());
    assert!(from.iter().any(|node| node.styles.as_slice().contains(&look::CHIP_HIGH)));
    let links: Vec<_> = from.iter().filter(|node| node.role == Role::Link).collect();
    assert!(
        from.iter().any(
            |node| node.styles.as_slice().contains(&look::CHIP) && node.name.as_deref() == Some(b"Shop".as_slice())
        )
    );
    assert_eq!(links.len(), 1, "standing requester only, no goal or milestone");
    assert_eq!(links[0].name.as_deref(), Some(b"Standing triager".as_slice()));
    let requester = links[0].id;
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
    fixture(QUESTION, false, 3, false, d::address::Filter { project: Some(f::PROJECT), ..d::address::Filter::ALL })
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
    if style == look::ASK_META {
        return &card_part(view, style)[0];
    }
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
    for name in ["In jig’s store".as_bytes(), b"In temper serve", b"Tell it something else"] {
        assert!(f::find(&home, Role::Button, name).is_some());
    }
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
    for (root, object, title, task, question_shown) in [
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
        let mut view = f::browser_page_view(&root);
        let styles = [
            look::NEEDS_BAR,
            look::ASK_META,
            look::FLOW_Q,
            look::ASK_CONTEXT,
            look::ASK_SAW,
            look::WHY,
            look::ASK_CHOICES,
            look::NEED_TELL,
        ];
        let order: Vec<_> = styles
            .iter()
            .filter(|s| **s != look::FLOW_Q || question_shown)
            .map(|s| main(&view).iter().position(|n| n.styles.as_slice().contains(s)).unwrap())
            .collect();
        assert!(order.windows(2).all(|p| p[0] < p[1]));
        if question_shown {
            assert_eq!(styled(&view, look::FLOW_Q).role, Role::Heading { level: 1 });
            assert_eq!(
                styled(&view, look::FLOW_Q).name.as_deref(),
                Some("Fix the dropped watch in jig’s store, or keep it alive in temper serve?".as_bytes())
            );
        } else {
            assert!(!main(&view).iter().any(|n| n.styles.as_slice().contains(&look::FLOW_Q)));
        }
        assert!(
            styled(&view, look::ASK_META)
                .name
                .as_ref()
                .unwrap()
                .ends_with(&skein_lib::bytes::concat(&[title, " · a question · under 1 min".as_bytes()]))
        );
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
        let root = fixture(words, false, 1, false, d::address::Filter::ALL);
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
        let filter = if read {
            d::address::Filter { project: Some(f::PROJECT), ..d::address::Filter::ALL }
        } else {
            d::address::Filter::ALL
        };
        let (mut root, _, watch) = fixture_watched(QUESTION, false, 1, false, filter, None);
        deliver_asked(&mut root, watch, Some(reach));
        let view = f::browser_page_view(&root);
        assert_eq!(styled(&view, look::WHY).name.as_deref(), Some(expected.as_bytes()), "{reach:?}");
    }
}

#[test]
fn tell_with_choices_folds_as_the_last_choice_and_reopens_with_an_undone_draft() {
    const SUMMARY: &[u8] = b"Tell it something else";
    const FIELD: &[u8] = b"Or tell it something else";
    const DRAFT: &[u8] = b"Try both first";
    let mut root = root();
    let object = object(1);
    act(&mut root, needs::Act::Open { object });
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
    act(&mut root, needs::Act::Open { object });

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
        let mut root = root();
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
            event(&mut root, Event::Act { action }, &mut Queue::uncapped());
            let lines = root.pages().needs().answered(f::NOW, needs::ANSWERED_ON_NEEDS, None);
            assert_eq!(lines[0].label, needs::Label::Reply(words.as_bytes().into()));
            assert_eq!(lines[0].subject, needs::Subject::Object(object(1)));
            assert_eq!(
                root.pages().needs().shown(root.pages().inbox().unwrap(), root.forge().approvals()).unwrap().object(),
                object(2)
            );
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
        for (root, short) in [
            (Box::new(fixture(words, cut, 1, false, d::address::Filter::ALL)), cut),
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

#[test]
fn phone_bar_links_home_and_counts_answered_including_cut() {
    for (projects, project, address) in [
        (1_u32, None, Address::Home { project: f::PROJECT }),
        (1, Some(f::PROJECT), Address::Home { project: f::PROJECT }),
        (2, None, Address::AllHome),
        (2, Some(f::PROJECT), Address::AllHome),
    ] {
        for more in [false, true] {
            let filter = d::address::Filter { project, ..d::address::Filter::ALL };
            let (mut root, _, decided) = fixture_role(QUESTION, false, 3, more, filter, None, false, projects);
            deliver_asked(&mut root, decided, None);
            let mut view = f::browser_page_view(&root);
            assert!(
                main(&view).iter().any(|node| node.styles.as_slice().contains(&look::NEEDS_BAR)),
                "bar for {projects} projects, filter {project:?}, more {more}: {:?}",
                root.pages().inbox()
            );
            let bar = styled(&view, look::NEEDS_BAR);
            assert_eq!(bar.role, Role::Slot);
            assert_eq!(main(&view)[1].id, bar.id, "the bar precedes the page");
            let nodes = main(&view);
            let start = nodes.iter().position(|node| node.id == bar.id).unwrap();
            let link = &nodes[start + 1];
            assert_eq!(link.role, Role::Link);
            assert_eq!(link.name.as_deref(), Some(b"Needs you".as_slice()));
            let place = &nodes[start + 1 + usize::try_from(link.size).unwrap()];
            assert!(place.styles.as_slice().contains(&look::NEEDS_BAR_AT), "the place follows the link");
            let link = link.id;
            assert_eq!(
                crate::act(&mut view, link, Act::Press),
                Some(d::Action::Pages(pages::Act::Go { address: address.clone() }))
            );
            assert_eq!(styled(&view, look::NEEDS_BAR_AT).role, Role::Text);
            assert_eq!(
                styled(&view, look::NEEDS_BAR_AT).name.as_deref(),
                Some(if more { b"1 of 3+".as_slice() } else { b"1 of 3" })
            );
            for name in
                [b"temper-flow-head".as_slice(), b"temper-dots", b"temper-dot", b"temper-dot-done", b"temper-next-up"]
            {
                assert!(
                    !main(&view).iter().any(|node| node
                        .styles
                        .as_slice()
                        .iter()
                        .any(|style| look::NAMES.style(*style) == Some(name)))
                );
            }
            assert!(!main(&view).iter().any(|node| node.role == Role::Figure));
            assert!(!has(&view, b"Next:"));
            assert!(!has(&view, b"The last one"));
            choose(&mut root, 1);
            let view = f::browser_page_view(&root);
            assert_eq!(
                styled(&view, look::NEEDS_BAR_AT).name.as_deref(),
                Some(if more { b"2 of 3+".as_slice() } else { b"2 of 3" })
            );
            choose(&mut root, 2);
            choose(&mut root, 3);
            let mut view = f::browser_page_view(&root);
            assert!(!main(&view).iter().any(|node| node.styles.as_slice().contains(&look::NEEDS_BAR)));
            let home = main(&view)
                .iter()
                .find(|node| node.role == Role::Link && node.name.as_deref() == Some(b"Home"))
                .unwrap()
                .id;
            assert_eq!(
                crate::act(&mut view, home, Act::Press),
                Some(d::Action::Pages(pages::Act::Go { address: address.clone() }))
            );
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
        let root = f::needs::with_task(task, d::address::Filter::ALL);
        let mut view = f::browser_page_view(&root);
        let expected = if change {
            "Shop · Store shape › S7 history in task logs › Keep task history · a question · under 1 min"
        } else {
            "Shop · Store shape › S7 history in task logs · a question · under 1 min"
        };
        assert_eq!(styled(&view, look::ASK_META).name.as_deref(), Some(expected.as_bytes()));
        let link = styled(&view, look::MS_FROM).id;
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
    let (mut root, _, decided) = fixture_watched(
        QUESTION,
        false,
        3,
        false,
        d::address::Filter { project: Some(f::PROJECT), ..d::address::Filter::ALL },
        None,
    );
    deliver_decided(&mut root, decided, temper_protocol_reaches::Kind::Tests, None);
    let view = f::browser_page_view(&root);
    assert!(!has(&view, b"Next:"));
    act(&mut root, needs::Act::Open { object: object(3) });
    assert!(has(&f::browser_page_view(&root), b"third"));
    assert_eq!(
        styled(&f::browser_page_view(&root), look::ASK_META).name.as_deref(),
        Some(b"third \xc2\xb7 a question \xc2\xb7 under 1 min".as_slice())
    );
    act(&mut root, needs::Act::Later { object: object(3) });
    choose(&mut root, 1);
    choose(&mut root, 2);
    let view = f::browser_page_view(&root);
    assert!(!has(&view, b"The last one"));
    assert!(has(&view, b"later"));
    assert!(has(&view, "Decided for you · 1".as_bytes()));
    assert!(!has(&view, b"for 24 hours, then in each task's history"));
    assert!(f::find(view.tree(), Role::Link, b"Limits").is_some());
    let nodes = main(&view);
    let answered = nodes.iter().position(|node| node.styles.as_slice().contains(&look::ANSWERED_SECTION)).unwrap();
    let decided = nodes
        .iter()
        .position(|node| node.role == Role::Region && node.name.as_deref() == Some("Decided for you · 1".as_bytes()))
        .unwrap();
    assert!(answered < decided);
}

#[test]
fn answered_lines_have_links_labels_and_undo_only_during_hold() {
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
        assert!(has(&view, b"welcome-stall:"));
        assert!(has(&view, label.as_bytes()));
        let title = f::find(view.tree(), Role::Link, b"welcome-stall").unwrap();
        assert_eq!(
            crate::act(&mut view, title, Act::Press),
            Some(d::Action::Pages(pages::Act::Go { address: Address::Task { task: f::INBOX_TASK } }))
        );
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
        let mut view = f::browser_page_view(&root);
        let action = press(&mut view, b"Backlog");
        assert_eq!(action, backlog);
        d::step(&mut root, &env, Event::Act { action }, &mut out);
        assert!(out.is_empty());

        let mut view = f::browser_page_view(&root);
        assert!(f::find(view.tree(), Role::Heading { level: 1 }, b"Nothing needs you.").is_some());
        let tree = view.tree();
        let toast = super::inbox::subtree(tree, super::inbox::styled(tree, look::TOAST));
        assert_eq!(f::nodes_text(toast).as_ref(), b"Answered: Backlog");
        let line = super::inbox::subtree(tree, super::inbox::styled(tree, look::ANSWERED));
        assert_eq!(f::nodes_text(line).as_ref(), b"The model picker keeps a later choice:Backlog");
        assert!(f::find(tree, Role::Link, title).is_none());
        let button =
            line.iter().find(|node| node.role == Role::Button && node.name.as_deref() == Some(b"Undo")).unwrap().id;
        let action = crate::act(&mut view, button, Act::Press).unwrap();
        assert_eq!(action, undo);
        if undone {
            d::step(&mut root, &env, Event::Act { action }, &mut out);
            assert!(out.is_empty());
            let view = f::browser_page_view(&root);
            assert!(f::find(view.tree(), Role::Heading { level: 1 }, title).is_some());
            assert!(!view.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&look::TOAST)));
            assert!(f::find(view.tree(), Role::Button, b"Undo").is_none());
        }
    }
    env.now = env.now.saturating_add(needs::HOLD);
    d::fire(&mut root, &env, &mut out);
    let _attempt = f::goal::sent_attempt(out);
    let view = f::browser_page_view(&root);
    let tree = view.tree();
    let line = super::inbox::subtree(tree, super::inbox::styled(tree, look::ANSWERED));
    assert_eq!(f::nodes_text(line).as_ref(), b"The model picker keeps a later choice:Backlog");
    assert!(f::find(tree, Role::Link, title).is_none());
    assert!(f::find(tree, Role::Button, b"Undo").is_none());
    assert!(f::find(tree, Role::Button, b"Backlog").is_none());
}

#[test]
fn done_with_and_without_lines_and_home_project() {
    for (answered, decided_rows) in [(false, false), (true, false), (false, true), (true, true)] {
        let (mut root, _, decided) =
            fixture_watched(QUESTION, false, u32::from(answered), false, d::address::Filter::ALL, None);
        if decided_rows {
            deliver_decided(&mut root, decided, temper_protocol_reaches::Kind::Tests, None);
        }
        if answered {
            choose(&mut root, 1);
        }
        let mut view = f::browser_page_view(&root);
        assert!(f::find(view.tree(), Role::Heading { level: 1 }, b"Nothing needs you.").is_some());
        assert!(has(&view, b"Every question is answered. Work carries on; Home tells you what changed."));
        assert_eq!(main(&view).iter().any(|n| n.styles.as_slice().contains(&look::ANSWERED)), answered);
        assert_eq!(has(&view, "Decided for you · 1".as_bytes()), decided_rows);
        if decided_rows {
            assert!(f::find(view.tree(), Role::Link, b"Which tests?").is_some());
            let limits = f::find(view.tree(), Role::Link, b"Limits").unwrap();
            assert_eq!(crate::href(&mut view, limits, None).as_deref(), Some(b"/deployment/limits".as_slice()));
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
        assert!(!main(&view).iter().any(|n| n.styles.as_slice().contains(&look::NEEDS_BAR)));
        let home = main(&view).iter().find(|n| n.role == Role::Link && n.name.as_deref() == Some(b"Home")).unwrap().id;
        assert_eq!(
            crate::act(&mut view, home, Act::Press),
            Some(d::Action::Pages(pages::Act::Go { address: Address::AllHome }))
        );
    }
}

#[test]
fn a_decision_detail_and_terminal_draw_the_recorded_rule() {
    use d::address::{Filter, InboxDetail};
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
    use d::address::{Filter, InboxDetail};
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
            Some(b"/needs/decided/1?project=1&kind=question".as_slice())
        );
    }
}

#[test]
fn decision_detail_opens_without_a_card_overlay_and_owns_overturn() {
    use d::address::{Filter, InboxDetail};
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
    let list = f::find(view.tree(), Role::Link, "Needs you · all projects".as_bytes()).unwrap();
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
    for (open, count, project, showing) in [
        (false, 0, None, 0),
        (true, 0, None, 0),
        (false, 4, None, 4),
        (true, 4, None, 4),
        (true, 1, None, 1),
        (true, 4, Some(f::PROJECT), 2),
        (false, 4, Some(f::SECOND_PROJECT), 2),
    ] {
        let mut root = decided_fixture(d::address::Filter { project, ..d::address::Filter::ALL }, count, open);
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
            assert_eq!(f::find(view.tree(), Role::Link, b"Limits").is_some(), browser);
            assert_eq!(f::find(view.tree(), Role::Button, b"Limits").is_some(), project.is_some() && !browser);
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
                    let limits = f::find(view.tree(), Role::Link, b"Limits").unwrap();
                    let me = root.pages().me(root.client());
                    assert_eq!(
                        crate::href(&mut view, limits, me),
                        d::address::print(&Address::Settings { project }, me)
                    );
                    let action = crate::act(&mut view, limits, Act::Press).unwrap();
                    assert_eq!(action, expected);
                    let before = root.pages().limits_focus();
                    let mut out = Queue::uncapped();
                    event(&mut root, Event::Act { action }, &mut out);
                    assert_eq!(root.pages().limits_focus(), before + 1);
                    assert!(out.iter().any(|request| *request
                        == d::Request::Show { address: Address::Settings { project }, replace: false }));
                } else {
                    let limits = f::find(view.tree(), Role::Button, b"Limits").unwrap();
                    let (node, act) =
                        f::terminal_command(view.tree(), &view.limits().tree, limits, b"Limits", heading.as_bytes());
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
        d::address::Filter::ALL,
        Some(b"triager"),
    );
    act(&mut questions, needs::Act::Open { object: object(1) });
    approvals(&mut questions, &[approval_row()], 0);

    let mut proposal = proposal(c::Proposer::Task(9));
    proposal.reason = words("Accept the plan. More context.");
    let mut funds = held(Some(c::HoldCategory::Budget));
    funds.task.chip.task = 11;
    funds.task.chip.title = words("Build the runner");
    let person = person();
    let person_task = person.task.task;
    let person_object = c::ObjectKey::PersonTask(person_task);
    let mut other = kinds(&[
        (person_object, c::Read::PersonTask { task: person_task }, c::ReadValue::PersonTask(Box::new(person))),
        proposal_row(proposal),
        held_row(funds),
    ]);
    act(&mut other, needs::Act::Open { object: person_object });

    for (root, expected) in [
        (
            &questions,
            &[("triager", "Should a goal take both findings?"), ("A change", "Approve A change on Forgejo")][..],
        ),
        (&other, &[("Task 9", "Accept the plan."), ("Build the runner", "31 of 40 used")][..]),
    ] {
        let view = f::browser_page_view(root);
        let tree = view.tree();
        let rows: Vec<_> = tree
            .nodes()
            .iter()
            .enumerate()
            .filter(|(_, n)| n.styles.as_slice().contains(&look::NEED_ROW))
            .map(|(at, _)| super::inbox::subtree(tree, at))
            .collect();
        for (title, short) in expected {
            let row = rows
                .iter()
                .find(|row| {
                    row.iter().any(|n| {
                        n.styles.as_slice().contains(&look::ASK_META)
                            && skein_lib::bytes::find(n.name.as_deref().unwrap_or_default(), title.as_bytes()).is_some()
                    })
                })
                .expect("closed row's from line");
            let question =
                row.iter().find(|n| n.styles.as_slice().contains(&look::ASK_QUESTION)).expect("closed row's SHORT");
            assert_eq!(question.name.as_deref(), Some(short.as_bytes()), "{title}");
        }
    }
}

fn styled_nodes(view: &crate::View, style: skein_ui::Style) -> &[skein_ui::Node] {
    let tree = view.tree();
    super::inbox::subtree(tree, super::inbox::styled(tree, style))
}

fn card_part(view: &crate::View, style: skein_ui::Style) -> &[skein_ui::Node] {
    let card = styled_nodes(view, look::ASK);
    let node = card.iter().find(|n| n.styles.as_slice().contains(&style)).expect("styled card part");
    let tree = view.tree();
    let at = tree.nodes().iter().position(|n| n.id == node.id).unwrap();
    super::inbox::subtree(tree, at)
}

fn assert_no_sheet(view: &crate::View) {
    assert!(
        !main(view).iter().any(|n| n.role == Role::Form && n.states.as_slice().contains(&skein_ui::State::FoldsAway))
    );
    assert!(!main(view).iter().any(|n| n.styles.as_slice().contains(&look::NEED_NAV)));
}

fn assert_pager(view: &crate::View, title: &[u8]) {
    assert_no_sheet(view);
    let pager = styled_nodes(view, look::ASK_PAGER);
    assert_eq!(pager[0].role, Role::Slot);
    assert!(skein_lib::bytes::find(&f::nodes_text(pager), title).is_some());
}

fn sheet(view: &crate::View) -> &[skein_ui::Node] {
    let card = styled_nodes(view, look::ASK);
    assert_eq!(card[0].role, Role::Form);
    assert!(card[0].states.as_slice().contains(&skein_ui::State::FoldsAway));
    assert!(card[0].styles.as_slice().contains(&look::ASK));
    assert!(!main(view).iter().any(|n| n.styles.as_slice().contains(&look::ASK_PAGER)));
    assert_eq!(card[1].role, Role::Group);
    assert!(card[1].styles.as_slice().contains(&look::NEED_NAV));
    card
}

fn assert_place(view: &crate::View, place: &[u8]) {
    assert_eq!(styled(view, look::NEEDS_BAR_AT).name.as_deref(), Some(place));
    let corner = styled_nodes(view, look::NEED_NAV);
    let at = usize::try_from(corner[1].size).unwrap().checked_add(1).unwrap();
    assert_eq!(corner[at].role, Role::Text);
    assert_eq!(f::nodes_text(&corner[at..=at]).as_ref(), place);
}

fn closed_rows(view: &crate::View) -> Vec<skein_ui::NodeId> {
    main(view).iter().filter(|n| n.styles.as_slice().contains(&look::NEED_ROW)).map(|n| n.id).collect()
}

#[test]
fn list_arrives_closed_with_a_phone_pager_and_opens_any_row_in_a_sheet() {
    for (filter, kicker, chips) in [
        (d::address::Filter::ALL, "Needs you · all projects", &["Shop", "Second", "Shop"][..]),
        (d::address::Filter { project: Some(f::PROJECT), ..d::address::Filter::ALL }, "Needs you · Shop", &[][..]),
    ] {
        let mut root = fixture(QUESTION, false, 3, false, filter);
        let address = root.pages().address().clone();
        let mut view = f::browser_page_view(&root);
        assert!(f::find(view.tree(), Role::Paragraph, kicker.as_bytes()).is_some());
        assert!(f::find(view.tree(), Role::Heading { level: 1 }, b"Three things need you.").is_some());
        assert!(f::find(view.tree(), Role::Heading { level: 2 }, "Needs you · 3".as_bytes()).is_some());
        assert!(f::find(view.tree(), Role::Text, b"oldest first").is_some());
        assert_pager(&view, b"welcome-stall");
        assert_eq!(styled(&view, look::NEEDS_BAR_AT).name.as_deref(), Some(b"1 of 3".as_slice()));
        let rows = closed_rows(&view);
        assert_eq!(rows.len(), 3);
        assert!(
            main(&view).iter().position(|n| n.id == rows[2]).unwrap()
                < main(&view).iter().position(|n| n.styles.as_slice().contains(&look::ASK_PAGER)).unwrap()
        );
        for (index, (id, name)) in rows.iter().zip(["welcome-stall", "forge-cards", "third"]).enumerate() {
            let at = view.tree().nodes().iter().position(|n| n.id == *id).unwrap();
            let row = super::inbox::subtree(view.tree(), at);
            let actual: Vec<_> = row
                .iter()
                .filter(|n| n.styles.as_slice().contains(&look::CHIP))
                .map(|n| core::str::from_utf8(n.name.as_deref().unwrap()).unwrap())
                .collect();
            let expected_chips = if chips.is_empty() { &[][..] } else { &chips[index..=index] };
            assert_eq!(actual, expected_chips);
            let text = f::nodes_text(row);
            assert!(skein_lib::bytes::find(&text, name.as_bytes()).is_some());
            assert!(skein_lib::bytes::find(&text, b"a question").is_some());
            assert!(skein_lib::bytes::find(&text, QUESTION.lines().next().unwrap().as_bytes()).is_some());
            assert_eq!(
                crate::act(&mut view, *id, Act::Press),
                Some(expected(needs::Act::Open {
                    object: object(u64::try_from(index).unwrap().checked_add(1).unwrap()),
                }))
            );
        }
        let action = crate::act(&mut view, rows[1], Act::Press).unwrap();
        let mut out = Queue::uncapped();
        event(&mut root, Event::Act { action }, &mut out);
        for request in &out {
            if let d::Request::Unlinked {
                request: jig_client::UnlinkedRequest::Down { down: jig_client::Down::Send { .. } },
            } = request
            {
                panic!("opening a card sends no operation");
            }
        }
        assert_eq!(root.pages().address(), &address);
        let view = f::browser_page_view(&root);
        assert!(skein_lib::bytes::find(&f::nodes_text(sheet(&view)), b"forge-cards").is_some());
        assert_eq!(closed_rows(&view).len(), 3);
        assert_place(&view, b"2 of 3");
        assert!(!has(&view, b"Next:"));
    }
}

#[test]
fn the_sheet_from_home_names_its_controls_and_close_restores_the_pager() {
    for (more, place) in [(false, b"2 of 3".as_slice()), (true, b"2 of 3+")] {
        let mut root = f::needs::from_home(3, more, 2);
        let mut view = f::browser_page_view(&root);
        let card = sheet(&view);
        assert_eq!(card[0].name.as_deref(), Some(QUESTION.lines().next().unwrap().as_bytes()));
        assert!(skein_lib::bytes::find(&f::nodes_text(card), b"forge-cards").is_some());
        assert_eq!(closed_rows(&view).len(), 3);
        assert_place(&view, place);
        let corner = styled_nodes(&view, look::NEED_NAV);
        let buttons: Vec<_> = corner.iter().filter(|node| node.role == Role::Button).collect();
        for (button, (name, shortcut)) in buttons.iter().zip([
            ("Previous need", Shortcut::LEFT),
            ("Next need", Shortcut::RIGHT),
            ("Close", Shortcut::ESCAPE),
        ]) {
            assert_eq!(button.name.as_deref(), Some(name.as_bytes()));
            let at = view.tree().nodes().iter().position(|n| n.id == button.id).unwrap();
            assert!(f::node_text(view.tree(), at).is_empty(), "the web look draws the glyph for {name}");
            assert_eq!(button.shortcut, Some(shortcut));
        }
        assert_eq!(buttons.len(), 3);
        assert!(buttons[2].styles.as_slice().contains(&look::NEED_CLOSE));
        let action = press(&mut view, b"Close");
        assert_eq!(action, expected(needs::Act::Close));
        f::root_event(&mut root, Event::Act { action });
        let view = f::browser_page_view(&root);
        assert_pager(&view, b"welcome-stall");
        assert_eq!(closed_rows(&view).len(), 3);
    }
}

#[test]
fn the_sheet_steps_in_list_order_without_wrapping() {
    let mut root = root();
    act(&mut root, needs::Act::Open { object: object(2) });
    let mut view = f::browser_page_view(&root);
    let action = press(&mut view, b"Next need");
    assert_eq!(action, expected(needs::Act::Open { object: object(3) }));
    f::root_event(&mut root, Event::Act { action });
    let mut view = f::browser_page_view(&root);
    assert!(skein_lib::bytes::find(&f::nodes_text(sheet(&view)), b"third").is_some());
    assert_place(&view, b"3 of 3");
    assert_step_disabled(&mut view, b"Next need");

    act(&mut root, needs::Act::Open { object: object(2) });
    let mut view = f::browser_page_view(&root);
    let action = press(&mut view, b"Previous need");
    assert_eq!(action, expected(needs::Act::Open { object: object(1) }));
    f::root_event(&mut root, Event::Act { action });
    let mut view = f::browser_page_view(&root);
    assert!(skein_lib::bytes::find(&f::nodes_text(sheet(&view)), b"welcome-stall").is_some());
    assert_place(&view, b"1 of 3");
    assert_step_disabled(&mut view, b"Previous need");
}

fn assert_step_disabled(view: &mut crate::View, name: &[u8]) {
    let button = styled_nodes(view, look::NEED_NAV).iter().find(|node| node.name.as_deref() == Some(name)).unwrap();
    assert!(button.states.as_slice().contains(&skein_ui::State::Disabled));
    let id = button.id;
    assert_eq!(crate::act(view, id, Act::Press), None);
}

#[test]
fn a_finding_neighbour_opens_as_a_finding() {
    let rows = f::groups::bugs();
    let finding = &rows[0];
    let id = pages::findings::Id { project: f::groups::PROJECT, number: finding.number };
    let mut root = f::groups::fixture(&[QUESTION], &[], &rows[..1], false);
    act(&mut root, needs::Act::Open { object: object(1) });
    let all = root.pages().needs().all(root.pages().inbox().unwrap(), root.forge().approvals());
    assert_eq!(all.len(), 2);
    let opened = expected(needs::Act::Open { object: object(1) });
    let direction = if d::Action::Pages(all[0].open()) == opened { b"Next need".as_slice() } else { b"Previous need" };
    drop(all);
    let mut view = f::browser_page_view(&root);
    let action = press(&mut view, direction);
    assert_eq!(action, d::Action::Pages(pages::Act::Finding(pages::findings::Act::Open { id })));
    f::root_event(&mut root, Event::Act { action });
    let view = f::browser_page_view(&root);
    assert_eq!(sheet(&view)[0].name.as_deref(), Some(finding.title.as_ref()));
    assert_eq!(closed_rows(&view).len(), 2);
}

#[test]
fn choices_advance_the_sheet_then_close_it_after_the_last_need() {
    let mut root = root();
    act(&mut root, needs::Act::Open { object: object(2) });
    for message in [2, 3] {
        let mut view = f::browser_page_view(&root);
        sheet(&view);
        let choice = "In jig’s store".as_bytes();
        let action = press(&mut view, choice);
        assert_eq!(action, expected(needs::Act::Choose { object: object(message), words: choice.into() }));
        f::root_event(&mut root, Event::Act { action });
    }
    let view = f::browser_page_view(&root);
    assert_pager(&view, b"welcome-stall");
    assert_eq!(closed_rows(&view).len(), 1);
}

#[test]
fn empty_column_until_delivered_and_terminal_keeps_its_list() {
    let (pending, _, _) = f::root_at(Address::Inbox { filter: d::address::Filter::ALL }, &f::domain_limits());
    let view = f::browser_page_view(&pending);
    assert_eq!(main(&view).len(), 1);
    let mut pending = f::ReadPage::new(Address::Inbox { filter: d::address::Filter::ALL });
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
    let (mut root, _, decided) = fixture_watched(QUESTION, false, 1, false, d::address::Filter::ALL, None);
    let view = f::browser_page_view(&root);
    assert_eq!(closed_rows(&view).len(), 1, "the row is kept while the card gets its reach");
    assert_no_sheet(&view);
    assert!(!main(&view).iter().any(|n| n.styles.as_slice().contains(&look::ASK_PAGER)));
    let terminal = f::page_view(&root);
    assert!(has(&terminal, b"Fix the dropped watch"));
    assert!(!has(&terminal, b"Reached you because"));
    deliver_asked(&mut root, decided, None);
    assert!(has(&f::browser_page_view(&root), b"Reached you because it was asked of you directly."));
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
    assert!(main(&view).iter().any(|n| n.styles.as_slice().contains(&look::ANSWERED)));
    assert_eq!(view.next_change(), Some(deadline));
    crate::build(&mut view, &root, deadline, &mut Queue::uncapped());
    assert!(!main(&view).iter().any(|n| n.styles.as_slice().contains(&look::ANSWERED)));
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
    let mut root = kinds(&[row]);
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
    let mut root = kinds(&[row]);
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
    act(&mut root, needs::Act::Open { object: next });
    super::toast::refuse_answer(
        &mut root,
        &env,
        attempt,
        c::Refusal::Limit { which: c::Limit::Admission { which: c::AdmissionLimit::Contract } },
    );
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
    act(&mut root, needs::Act::Open { object });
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
    let mut root = fixture_title(QUESTION, false, 1, false, d::address::Filter::ALL, Some(b""));
    let view = f::browser_page_view(&root);
    assert!(has(&view, b"Task 9"));
    assert_eq!(
        styled(&view, look::ASK_META).name.as_deref(),
        Some(b"Shop \xc2\xb7 Task 9 \xc2\xb7 a question \xc2\xb7 under 1 min".as_slice())
    );
    choose(&mut root, 1);
    let view = f::browser_page_view(&root);
    assert!(has(&view, b"Task 9:"));
    assert!(f::find(view.tree(), Role::Link, b"Task 9").is_some());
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
        let root = f::needs::with_task(task, d::address::Filter::ALL);
        let view = f::browser_page_view(&root);
        assert_eq!(
            styled(&view, look::ASK_META).name.as_deref(),
            Some(format!("Shop · {expected} › {expected} › {expected} · a question · under 1 min").as_bytes())
        );
        let from = card_part(&view, look::ASK_META);
        let links: Vec<_> = from.iter().filter(|n| n.role == Role::Link).collect();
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
        (held_row(held), Some("The Ready page waits for this decision.")),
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
        let root = kinds(&[row]);
        let view = f::browser_page_view(&root);
        assert_eq!(
            main(&view).iter().find(|n| n.styles.as_slice().contains(&look::FLOW_Q)).and_then(|n| n.name.as_deref()),
            heading.map(str::as_bytes)
        );
        assert!(f::find(view.tree(), Role::Link, cut.as_bytes()).is_some());
        assert!(!has(&view, long.as_bytes()));
        let terminal = f::page_view(&root);
        assert!(has(&terminal, format!("T{number} {cut}").as_bytes()));
        assert!(f::find(terminal.tree(), Role::Heading { level: 3 }, cut.as_bytes()).is_some());
        assert!(!has(&terminal, long.as_bytes()));
    }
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
    let row = (
        c::ObjectKey::PersonTask(person.task.task),
        c::Read::PersonTask { task: person.task.task },
        c::ReadValue::PersonTask(Box::new(person)),
    );
    card_words(row, written, cut, drawn);
}

fn card_words(row: (c::ObjectKey, c::Read, c::ReadValue), written: &str, cut: bool, drawn: bool) {
    let root = kinds(&[row]);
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
        let root = kinds(&[proposal_row(proposal)]);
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
    let mut root = fixture_title(QUESTION, false, 1, false, d::address::Filter::ALL, Some(long.as_bytes()));
    choose(&mut root, 1);
    for w in [f::browser_words(), f::words()] {
        let mut builder = skein_ui::Builder::new(&f::tree_limits());
        let mut bindings = crate::frame::Bindings::new(128);
        crate::pages::needs::main(
            &mut builder,
            &root,
            &w,
            &mut bindings,
            4,
            &mut crate::words::Times::new(f::NOW),
            &crate::forge_sign_in::Forges::new(),
        );
        let tree = builder.finish();
        let nodes = super::inbox::subtree(&tree, super::inbox::styled(&tree, look::ANSWERED));
        let link = nodes.iter().find(|n| n.role == Role::Link).unwrap();
        assert_eq!(link.name.as_deref(), Some(cut.as_bytes()));
        assert!(skein_lib::bytes::find(&f::nodes_text(nodes), b"In the store").is_some());
        assert_eq!(
            bindings.decode(link.binding.unwrap().token, Act::Press),
            Some(d::Action::Pages(pages::Act::Go { address: Address::Task { task: f::INBOX_TASK } }))
        );
    }
}

fn ordered(view: &crate::View) {
    let positions: Vec<_> = [look::ASK_META, look::FLOW_Q, look::ASK_CONTEXT, look::ASK_CHOICES]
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
        let root = kinds(&[proposal_row(p)]);
        let mut view = f::browser_page_view(&root);
        assert_eq!(
            styled(&view, look::WHY).name.as_deref(),
            Some(b"Reached you because a proposal always waits for whoever may accept it.".as_slice())
        );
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
        let root = kinds(&[proposal_row(p)]);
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
        styled(&f::browser_page_view(&kinds(&[proposal_row(p)])), look::FLOW_Q).name.as_deref(),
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
        let root = kinds(&[proposal_row(p)]);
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
        let root = kinds(&[held_row(held)]);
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
        let root = kinds(&[held_row(h)]);
        let mut view = f::browser_page_view(&root);
        ordered(&view);
        assert_eq!(
            styled(&view, look::FLOW_Q).name.as_deref(),
            Some(if reason.is_some() {
                b"The Ready page waits for this decision.".as_slice()
            } else {
                b"This task is held."
            })
        );
        assert!(!has(&view, b"Both halves of the store task run."));
        assert_eq!(has(&view, b"The Ready page waits"), reason.is_some());
        assert!(skein_lib::bytes::find(styled(&view, look::ASK_META).name.as_ref().unwrap(), b"held").is_some());
        assert_eq!(styled(&view, look::RECOMMENDED).name.as_deref(), Some(b"Release".as_slice()));
        assert!(f::find(view.tree(), Role::Disclosure, b"Leave held").is_some());
        for (name, act) in [(b"Release".as_slice(), c::ActKind::Release), (b"Leave held", c::ActKind::LeaveHeld)] {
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
    let root = held_job_root();
    for (mut view, card_style, from_style) in
        [(f::browser_page_view(&root), look::ASK, look::ASK_META), (f::page_view(&root), look::CARD, look::META)]
    {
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
    let root = kinds(&[held_row(held(Some(c::HoldCategory::Stalled)))]);
    for view in [f::browser_page_view(&root), f::page_view(&root)] {
        assert_eq!(f::find(view.tree(), Role::Link, ITS_OUTPUT), None);
    }
    for words in [f::browser_words(), f::words()] {
        let (tree, _) = home_card(&root, &words);
        assert_eq!(f::find(&tree, Role::Link, ITS_OUTPUT), None);
    }
}

#[test]
fn held_and_funds_cards_keep_the_question_words_and_acts_without_raw_hold_facts() {
    for (reason, question) in [
        (c::HoldCategory::EffectFailed, "Forge could not release this task's resources."),
        (c::HoldCategory::Budget, "31 of 40 used."),
    ] {
        let mut held = held(Some(reason));
        held.task.chip.title = words("Release the runner");
        held.task.spec.specification.words = words("Release the runner\nIt waits on CI.");
        held.task.spec.specification.parameters = List::from_boxed(Box::new([
            c::ParameterDocument::Number { name: 1, value: 2 },
            c::ParameterDocument::Number { name: 2, value: 6765 },
        ]));
        held.task.hold.as_mut().unwrap().words = Some(words(
            "forge could not release this task's resources; resolve this reason, then task release 6978 --hold 1; or task cancel 6978 REASON",
        ));
        let root = kinds(&[held_row(held)]);
        for (view, browser) in [(f::browser_page_view(&root), true), (f::page_view(&root), false)] {
            let card = super::inbox::subtree(
                view.tree(),
                super::inbox::styled(view.tree(), if browser { look::ASK } else { look::CARD }),
            );
            let drawn = f::nodes_text(card);
            for hidden in [b"Parameter 1".as_slice(), b"Parameter 2", b"task release", b"task cancel", b"Hold revision"]
            {
                assert!(skein_lib::bytes::find(&drawn, hidden).is_none(), "{hidden:?}");
            }
            assert!(skein_lib::bytes::find(&drawn, b"It waits on CI.").is_some());
            let q = card.iter().position(|n| n.name.as_deref() == Some(question.as_bytes())).unwrap();
            let body = card
                .iter()
                .position(|n| n.text.iter().any(|run| skein_lib::bytes::find(&run.text, b"It waits on CI.").is_some()))
                .unwrap();
            let release = card
                .iter()
                .position(|n| {
                    n.role == Role::Button
                        && n.name.as_deref() == Some(if browser { b"Release".as_slice() } else { b"Release task" })
                })
                .unwrap();
            assert!(q < body && body < release);
            assert!(card.iter().any(|n| n.role == (if browser { Role::Disclosure } else { Role::Button })
                && n.name.as_deref() == Some(b"Leave held")));
            if browser {
                assert_eq!(styled(&view, look::FLOW_Q).name.as_deref(), Some(question.as_bytes()));
                let from = card_part(&view, look::ASK_META);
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
                skein_lib::bytes::find(&drawn, b"Insufficient activation budget.").is_some(),
                reason == c::HoldCategory::Budget
            );
        }
    }
}

#[test]
fn a_person_question_keeps_words_past_its_title_but_keeps_the_title_for_a_task_requester() {
    for (requester, question_shown) in [(c::Requester::Person(73), false), (c::Requester::Task(42), true)] {
        let root = word_person("Release the runner\nIt waits on CI.", false, false, requester);
        let view = f::browser_page_view(&root);
        assert_eq!(main(&view).iter().any(|n| n.styles.as_slice().contains(&look::FLOW_Q)), question_shown);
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
    assert!(skein_lib::bytes::find(&held, b"The Ready page waits for this decision.").is_some());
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
        let root = kinds(&[held_row(held(Some(reason)))]);
        let view = f::browser_page_view(&root);
        let funds = reason == c::HoldCategory::Budget;
        assert_eq!(
            styled(&view, look::WHY).name.as_deref(),
            Some(if funds {
                b"Reached you because money past a budget always waits for you.".as_slice()
            } else {
                b"Reached you because a held task always waits for whoever may release it."
            })
        );
        assert_eq!(
            styled(&view, look::FLOW_Q).name.as_deref(),
            Some(if funds { b"31 of 40 used.".as_slice() } else { b"The Ready page waits for this decision." })
        );
        assert_eq!(
            skein_lib::bytes::find(styled(&view, look::ASK_META).name.as_ref().unwrap(), b"funds").is_some(),
            funds
        );
        assert!(f::find(view.tree(), Role::Button, b"Release").is_some());
        assert!(f::find(view.tree(), Role::Button, b"Leave held").is_some());
        assert!(!has(&view, b"$"));
        assert!(f::find(view.tree(), Role::Button, b"Add $10").is_none());
    }
}

#[test]
fn a_budget_escalation_is_an_ordinary_hold_when_budgets_are_off() {
    let mut escalation = held(Some(c::HoldCategory::Budget));
    escalation.task.spec.specification.words = words("first-run-projects\nBoth halves of the store task run.");
    let mut root = kinds(&[held_row(escalation)]);
    for (budgets, question, funds) in
        [(c::Budgets::On, b"31 of 40 used.".as_slice(), true), (c::Budgets::Off, b"This task is held.", false)]
    {
        f::set_fixture_budgets(&mut root, budgets);
        for (view, release) in
            [(f::page_view(&root), b"Release task".as_slice()), (f::browser_page_view(&root), b"Release")]
        {
            assert!(has(&view, question));
            for fact in [
                b"31 of 40 used.".as_slice(),
                b"money past a budget always waits for you.",
                b"Insufficient activation budget.",
            ] {
                assert_eq!(has(&view, fact), funds, "{fact:?}");
            }
            assert!(!has(&view, b"The Ready page waits for this decision."));
            assert!(has(&view, b"Both halves of the store task run."));
            assert!(f::find(view.tree(), Role::Button, release).is_some());
            assert!(
                f::find(view.tree(), Role::Button, b"Leave held").is_some()
                    || f::find(view.tree(), Role::Disclosure, b"Leave held").is_some()
            );
        }
    }
}

#[test]
fn person_spec_and_plain_acts() {
    let person = person();
    let object = c::ObjectKey::PersonTask(person.task.task);
    let root =
        kinds(&[(object, c::Read::PersonTask { task: person.task.task }, c::ReadValue::PersonTask(Box::new(person)))]);
    let mut view = f::browser_page_view(&root);
    ordered(&view);
    assert!(!main(&view).iter().any(|n| n.styles.as_slice().contains(&look::FLOW_Q)));
    assert!(f::find(view.tree(), Role::Link, b"Review the plan").is_some());
    assert!(!has(&view, b"Read the proposed plan and record your review."));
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
    let expectations = ["Accept the plan.", "first-run-projects", "31 of 40 used", "Review the plan"];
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
        (&h, b"Leave held", c::ActKind::LeaveHeld, None),
        (&h, b"Release", c::ActKind::Release, Some(b"Release this task?".as_slice())),
    ] {
        let mut root = kinds(core::slice::from_ref(row));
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
    assert!(!main(&view).iter().any(|n| n.styles.as_slice().contains(&look::ANSWERED)));
    assert!(root.pages().needs().answered(f::NOW, needs::ANSWERED_ON_NEEDS, None).is_empty());
}

#[test]
fn a_refresh_of_the_same_rows_leaves_the_tree_unchanged() {
    for filter in [d::address::Filter::ALL, d::address::Filter { project: Some(f::PROJECT), ..d::address::Filter::ALL }]
    {
        let (mut root, watch, decided) = fixture_watched(QUESTION, false, 1, false, filter, None);
        deliver_asked(&mut root, decided, None);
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
    let filter = d::address::Filter { project: Some(f::PROJECT), ..d::address::Filter::ALL };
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
    let mut page = f::ReadPage::new(Address::Inbox { filter: d::address::Filter::ALL });
    page.drop_inbox();
    assert!(f::find(f::browser_page_view(&page.root).tree(), Role::Status, b"Behind").is_some());
    empty_column(&page.root);
}

#[test]
fn lost_section_reads_are_no_answer() {
    let mut page = f::ReadPage::new(Address::Inbox {
        filter: d::address::Filter { project: Some(f::PROJECT), ..d::address::Filter::ALL },
    });
    page.refresh_inbox();
    page.sections(true);
    empty_column(&page.root);
}

#[test]
fn a_known_empty_stays_through_a_refresh() {
    let mut page = f::ReadPage::new(Address::Inbox {
        filter: d::address::Filter { project: Some(f::PROJECT), ..d::address::Filter::ALL },
    });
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
        assert_eq!(styled(&view, look::NEEDS_BAR).role, Role::Slot);
        assert!(has(&view, b"1 of 1"));
        assert!(!has(&view, b"The last one"));
    }
    let mut root = fixture(QUESTION, false, 1, false, d::address::Filter::ALL);
    let row = approval_row();
    approvals(&mut root, core::slice::from_ref(&row), 1);
    let mut view = f::browser_page_view(&root);
    assert!(has(&view, b"1 of 2+"));
    assert!(!has(&view, b"Next:"));
    act(&mut root, needs::Act::Later { object: object(1) });
    f::build(&mut view, &root);
    assert!(has(&view, b"Approve A change on Forgejo"));
    act(&mut root, needs::Act::Later { object: c::ObjectKey::Task(row.task) });
    assert_eq!(root.pages().needs().needs(root.pages().inbox().unwrap(), root.forge().approvals()).len(), 2);
    let open = root.pages().needs().needs(root.pages().inbox().unwrap(), root.forge().approvals());
    assert_eq!(open.first().unwrap().object(), object(1));
    assert_eq!(open.last().unwrap().object(), c::ObjectKey::Task(row.task));
    // A fresh question comes before the approval marked later, without changing its count.
    choose(&mut root, 1);
    f::build(&mut view, &root);
    assert!(has(&view, b"an approval"));
    assert!(has(&view, b"later"));
    let terminal = f::page_view(&root);
    assert!(!has(&terminal, b"an approval"));
    let mut sign_in = crate::forge_sign_in::Forges::new();
    sign_in.read("3 forgejo https://sign-in.example/root owned");
    let mut view = f::view_of(f::browser_words());
    view.forge_sign_in(sign_in);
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
    let root = f::needs::asked_root();
    let view = f::browser_page_view(&root);
    let line = styled(&view, look::WHY);
    assert_eq!(line.role, Role::Paragraph);
    assert_eq!(
        line.name.as_deref(),
        Some(
            "Reached you because it is an implementation choice, which asks you unless your dial is hands-off."
                .as_bytes()
        )
    );
    assert_eq!(line.size, 2, "paragraph and its text leaf, with no child controls");
    assert!(line.binding.is_none());
    assert!(main(&view).iter().all(|node| {
        node.name.as_deref().is_none_or(|name| !name.starts_with(b"Stop asking") && name != b"Keep asking")
    }));
}
