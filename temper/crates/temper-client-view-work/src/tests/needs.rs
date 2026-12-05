//! Browser needs words, roles and acts (temper/docs/design/client/pages/README.md).
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary tests inspect semantic subtrees and actions"
)]
use super::fixtures as f;

use temper_client_domain::{self as d};

pub(super) use super::fixtures::needs::{
    approval_row, approvals, check_size, fixture, kinds, person, proposal, size_cases,
};

fn approval_people(people: &[(u64, &str)]) -> Box<[d::forge::approvals::ApprovalPerson]> {
    people
        .iter()
        .map(|&(person, name)| d::forge::approvals::ApprovalPerson { person, name: name.as_bytes().into() })
        .collect()
}

#[test]
#[expect(clippy::too_many_lines, reason = "each row pins a distinct who-sentence rule in 4.1")]
fn approval_context_names_who_signed_and_who_can_still_sign() {
    use crate::pages::approval::{sentences, who};
    use d::forge::approvals::{ApprovalSet, Row, Yours};
    let w = f::browser_words();
    let row = Row {
        role: 2,
        required: 2,
        counted: 1,
        signed: approval_people(&[(2, "Sam")]),
        can_sign: approval_people(&[(1, "Ann"), (3, "Kit")]),
        sets: Box::new([ApprovalSet { number: 1, name: b"payments".as_slice().into() }]),
        ..approval_row()
    };
    assert_eq!(
        sentences(&row, 1, &w).as_ref(),
        [
            Box::<[u8]>::from(b"This project's landing rule 1 asks for 2 approvals by members.".as_slice()),
            b"Signs off changes to payments.".as_slice().into(),
            b"1 of 2 signed: Sam; you or Kit can give the second.".as_slice().into(),
        ]
    );
    for (required, counted, yours, signed, can, more, expected) in [
        (1, 0, Yours::Counts, &[][..], &[(1, "Ann")][..], 0, None),
        (1, 0, Yours::NoAccount, &[], &[(3, "Kit"), (2, "Sam")], 0, Some("Kit or Sam can give it.")),
        (2, 1, Yours::TooFew, &[(2, "Sam")], &[], 0, Some("1 of 2 signed: Sam.")),
        (
            2,
            1,
            Yours::Counts,
            &[(2, "Sam")],
            &[(1, "Ann"), (3, "Kit")],
            3,
            Some("1 of 2 signed: Sam; you, Kit or 3 others can give the second."),
        ),
        (
            4,
            3,
            Yours::Counts,
            &[(2, "Sam")],
            &[(1, "Ann")],
            0,
            Some("3 of 4 signed: Sam and 2 others; you can give the fourth."),
        ),
        (
            4,
            3,
            Yours::Counts,
            &[(2, "Sam"), (3, "Kit")],
            &[(1, "Ann")],
            1,
            Some("3 of 4 signed: Sam, Kit and one other; you or one other can give the fourth."),
        ),
        (
            3,
            2,
            Yours::Counts,
            &[(2, "Sam"), (3, "Kit")],
            &[(1, "Ann")],
            0,
            Some("2 of 3 signed: Sam and Kit; you can give the third."),
        ),
        (
            11,
            10,
            Yours::Counts,
            &[(2, "Sam")],
            &[(1, "Ann")],
            0,
            Some("10 of 11 signed: Sam and 9 others; you can give the next."),
        ),
        (
            9,
            8,
            Yours::Counts,
            &[(2, "Sam")],
            &[(1, "Ann")],
            0,
            Some("8 of 9 signed: Sam and 7 others; you can give the ninth."),
        ),
        (2, 1, Yours::Counts, &[(2, "")], &[(1, "Ann")], 0, Some("1 of 2 signed: someone; you can give the second.")),
        (2, 0, Yours::TooFew, &[], &[(1, "Ann")], 0, Some("You can give the first.")),
        (2, 0, Yours::OtherRole, &[], &[(2, "")], 0, Some("Someone can give the first.")),
        (2, 0, Yours::TooFew, &[], &[], 0, None),
        (2, 1, Yours::TooFew, &[(1, "Ann")], &[], 0, Some("1 of 2 signed: you.")),
    ] {
        let row = Row {
            required,
            counted,
            yours,
            signed: approval_people(signed),
            can_sign: approval_people(can),
            can_sign_more: more,
            ..approval_row()
        };
        assert_eq!(who(&row, 1, &w).as_deref(), expected.map(str::as_bytes), "{row:?}");
    }
    let row = Row {
        yours: Yours::NoAccount,
        whole: false,
        can_sign: approval_people(&[(3, "Kit"), (2, "Sam")]),
        ..approval_row()
    };
    let context = sentences(&row, 1, &w);
    assert_eq!(context[1].as_ref(), b"Kit or Sam can give it.");
    assert_eq!(context[2].as_ref(), b"There are too many reviews to read them all, so one may already count.");
    assert_eq!(context[3].as_ref(), b"temper knows no Forgejo account of yours, so your review wouldn't count.");
}

const DUE: u64 = 3_610_000_000_000;
const BEFORE_DUE: skein_lib::Wall = skein_lib::Wall::from_nanos(DUE - 1);
const AT_DUE: skein_lib::Wall = skein_lib::Wall::from_nanos(DUE);

fn bounded_needs() -> d::Domain {
    use super::fixtures::needs::{deliver_asked, event, fixture_watched};
    use jig_client::contract::{self as c, AtBound, waits::Bound};
    use skein_lib::Queue;
    const COUNT: u32 = 5;
    let (mut root, watch, decided) = fixture_watched("A question?", false, COUNT, false, d::address::Filter::ALL, None);
    deliver_asked(&mut root, decided, None);
    let mut rows = root.pages().inbox().unwrap().rows.clone();
    for (index, then) in [(0, AtBound::Overdue), (1, AtBound::PassUp), (COUNT - 1, AtBound::Overdue)] {
        rows.get_mut(index).unwrap().bound = Some(Bound::At { at: AT_DUE, then });
    }
    event(
        &mut root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Inbox(Box::new(f::documents::inbox(
                        rows,
                        COUNT,
                        c::Count { value: 0, limited: false },
                        0,
                        false,
                    )))),
                },
            },
        },
        &mut Queue::uncapped(),
    );
    let inbox = root.pages().inbox().unwrap();
    assert!(inbox.cards.get(0).unwrap().page.is_some(), "the first need is a read card");
    assert_eq!(inbox.cards.len(), COUNT - 1, "the last need has only its row");
    root
}

fn inbox_tree(root: &d::Domain, words: &crate::words::Words, times: &mut crate::words::Times) -> skein_ui::Tree {
    draw_inbox(root, words, times).0
}

fn draw_inbox(
    root: &d::Domain,
    words: &crate::words::Words,
    times: &mut crate::words::Times,
) -> (skein_ui::Tree, crate::bindings::Bindings) {
    let mut b = skein_ui::Builder::new(&f::tree_limits());
    let mut bindings = crate::bindings::Bindings::new(256);
    crate::pages::inbox::main(&mut b, root, words, &mut bindings, 32, times, &crate::forge_sign_in::Forges::new());
    (b.finish(), bindings)
}

#[test]
fn needs_you_marks_only_overdue_bounds_after_the_age() {
    use crate::{look, words::Times};
    let root = bounded_needs();
    let words = f::browser_words();
    let mut times = Times::new(BEFORE_DUE);
    let before = inbox_tree(&root, &words, &mut times);
    assert!(!core::str::from_utf8(&f::text(&before)).unwrap().contains("Overdue"));
    assert_eq!(times.next, Some(AT_DUE), "a redraw is due even if the displayed age stays the same");

    let tree = inbox_tree(&root, &words, &mut Times::new(AT_DUE));
    assert!(f::find(&tree, skein_ui::Role::Text, b"oldest first").is_some());
    let parts: Vec<_> = tree
        .nodes()
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            [look::NEED_ROW, look::ASK_PAGER]
                .into_iter()
                .find(|style| node.styles.as_slice().contains(style))
                .map(|style| (index, style))
        })
        .collect();
    let expected = [
        (look::NEED_ROW, true),  // The first need also has a pager card.
        (look::NEED_ROW, false), // Pass-up, not overdue.
        (look::NEED_ROW, false),
        (look::NEED_ROW, false),
        (look::NEED_ROW, true), // The last need has not been read.
        (look::ASK_PAGER, true),
    ];
    assert_eq!(parts.len(), expected.len());
    for ((start, style), (expected_style, marked)) in parts.into_iter().zip(expected) {
        assert_eq!(style, expected_style);
        let meta = f::inbox::subtree(&tree, start)
            .iter()
            .position(|node| node.styles.as_slice().contains(&look::ASK_META))
            .expect("need from line");
        let index = start + meta;
        let text = f::node_text(&tree, index);
        let text = core::str::from_utf8(&text).unwrap();
        assert_eq!(text.contains("Overdue"), marked, "{text}");
        if marked {
            assert!(text.ends_with(" · 1 h · Overdue"), "{text}");
        }
        assert_eq!(
            f::inbox::subtree(&tree, index).iter().any(|part| part.styles.as_slice().contains(&look::NEED_OVERDUE)),
            marked,
            "{text}"
        );
    }
    assert_eq!(core::str::from_utf8(&f::text(&tree)).unwrap().matches("Overdue").count(), 3);
}

#[test]
fn approval_cards_mark_overdue_after_age_at_the_bound() {
    use crate::{look, words::Times};
    // The approval fixture's age changes on minute boundaries from the epoch.
    const AGE_TICK: skein_lib::Wall = skein_lib::Wall::from_nanos(3_660_000_000_000);
    const AFTER_DUE: skein_lib::Wall = skein_lib::Wall::from_nanos(DUE + 1);
    const AGE: &str = "A change · an approval · 1 h";
    const OVERDUE: &str = "A change · an approval · 1 h · Overdue";

    let words = f::browser_words();
    for (bound, now, next, line, marked) in [
        (Some(AT_DUE), BEFORE_DUE, AT_DUE, AGE, false),
        (Some(AT_DUE), AT_DUE, AGE_TICK, OVERDUE, true),
        (Some(AT_DUE), AFTER_DUE, AGE_TICK, OVERDUE, true),
        (None, AT_DUE, AGE_TICK, AGE, false),
    ] {
        let mut root = kinds(&[]);
        approvals(&mut root, &[d::forge::approvals::Row { bound, ..approval_row() }], 0);
        let mut times = Times::new(now);
        let tree = inbox_tree(&root, &words, &mut times);
        let (index, node) = tree
            .nodes()
            .iter()
            .enumerate()
            .find(|(_, node)| node.styles.as_slice().contains(&look::ASK_META))
            .expect("approval mono line");
        let named = core::str::from_utf8(node.name.as_deref().unwrap()).unwrap();
        assert!(named.ends_with(line), "approval mono line: {named:?}");
        let meta = f::inbox::subtree(&tree, index);
        assert_eq!(meta.iter().any(|part| part.styles.as_slice().contains(&look::NEED_OVERDUE)), marked);
        assert_eq!(times.next, Some(next), "redraw at the bound or the next age tick");
    }
}

#[test]
fn terminal_inbox_marks_overdue_after_the_wait() {
    use crate::words::{Shell, Times};
    let root = bounded_needs();
    let words = f::english(Shell::Terminal);
    for (wall, marked) in [(BEFORE_DUE, 0), (AT_DUE, 2)] {
        let tree = inbox_tree(&root, &words, &mut Times::new(wall));
        let mut print = skein_ui_text::Print::new(&f::tree_limits()).unwrap();
        skein_ui_text::render(&tree, b"temper", None, &mut print);
        let text = core::str::from_utf8(print.text.as_slice()).unwrap();
        assert_eq!(text.matches("overdue").count(), marked, "{text}");
        assert_eq!(text.matches("1 h · overdue").count(), marked, "{text}");
    }
}

#[test]
fn a_follow_card_says_what_ended_and_how_to_act() {
    use crate::{look, words::Times};
    use f::needs::{FOLLOW_SHORT, FOLLOW_TITLE, approvals_with_follows, follow_need};
    let mut root = kinds(&[]);
    let words = f::browser_words();
    for (others, extra, result) in [
        (0, "", b"cancelled by task 9".as_slice()),
        (1, "One more of its landings ended so too.", b"cancelled by task 9.".as_slice()),
        (2, "2 more of its landings ended so too.", b"cancelled by task 9".as_slice()),
    ] {
        let row = d::forge::approvals::FollowNeed { others, words: result.into(), ..follow_need() };
        approvals_with_follows(&mut root, &[], 0, &[row]);
        let tree = inbox_tree(&root, &words, &mut Times::new(BEFORE_DUE));
        let meta = tree.nodes().iter().find(|node| node.styles.as_slice().contains(&look::ASK_META)).unwrap();
        let name = core::str::from_utf8(meta.name.as_deref().unwrap()).unwrap();
        assert!(name.ends_with(&format!("{FOLLOW_TITLE} · a follow · 1 h")), "{name}");
        assert!(f::find(&tree, skein_ui::Role::Heading { level: 1 }, FOLLOW_SHORT.as_bytes()).is_some());
        let context: Vec<_> = tree
            .nodes()
            .iter()
            .enumerate()
            .filter(|(_, node)| node.styles.as_slice().contains(&look::ASK_CONTEXT))
            .map(|(index, _)| String::from_utf8(f::node_text(&tree, index).into_vec()).unwrap())
            .collect();
        let commands = "Start it again with temper ctl follow start --project 2 3 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef, or skip it with temper ctl follow skip --project 2 3 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef --reason TEXT.";
        let mut expected = vec!["Its change ended without landing: cancelled by task 9."];
        if !extra.is_empty() {
            expected.push(extra);
        }
        expected.push(commands);
        assert_eq!(context, expected);
    }
}

#[test]
fn a_follow_card_marks_overdue_and_ticks_at_its_bound() {
    use crate::{look, words::Times};
    use f::needs::{approvals_with_follows, follow_need};
    let mut root = kinds(&[]);
    let row = follow_need();
    let bound = row.bound;
    approvals_with_follows(&mut root, &[], 0, &[row]);
    let words = f::browser_words();
    for (now, suffix) in [(BEFORE_DUE, " · 1 h"), (AT_DUE, " · 1 h · Overdue")] {
        let mut times = Times::new(now);
        let tree = inbox_tree(&root, &words, &mut times);
        let (index, _) = tree
            .nodes()
            .iter()
            .enumerate()
            .find(|(_, node)| node.styles.as_slice().contains(&look::ASK_META))
            .expect("follow mono line");
        let line = f::node_text(&tree, index);
        assert!(line.ends_with(suffix.as_bytes()), "{line:?}");
        let mark =
            f::inbox::subtree(&tree, index).iter().any(|node| node.styles.as_slice().contains(&look::NEED_OVERDUE));
        assert_eq!(mark, now == bound);
        if now < bound {
            assert_eq!(times.next, Some(bound));
        }
    }
}

#[test]
fn a_follow_opens_the_change_and_later_keys_the_follow_task() {
    use crate::{look, words::Times};
    use d::pages::{Act, needs};
    use f::needs::{FOLLOW_TITLE, approvals_with_follows, follow_need};
    use jig_client::contract::ObjectKey;
    use skein_ui::{Act as Press, Role};
    let row = follow_need();
    let task = row.task.unwrap();
    let words = f::browser_words();
    for (change, opens) in [(row.change, row.change.unwrap()), (None, task)] {
        let mut root = kinds(&[]);
        approvals_with_follows(&mut root, &[], 0, &[d::forge::approvals::FollowNeed { change, ..row.clone() }]);
        let (tree, bindings) = draw_inbox(&root, &words, &mut Times::new(BEFORE_DUE));
        for (role, name, action) in [
            (Role::Link, FOLLOW_TITLE, Act::Go { address: d::Address::Task { task } }),
            (Role::Button, "Open", Act::Go { address: d::Address::Task { task: opens } }),
            (Role::Button, "Later", Act::Needs(needs::Act::Later { object: ObjectKey::Task(task) })),
        ] {
            let node = tree
                .nodes()
                .iter()
                .find(|node| node.role == role && node.name.as_deref() == Some(name.as_bytes()))
                .expect("follow action");
            assert!(!node.styles.as_slice().contains(&look::RECOMMENDED));
            assert_eq!(bindings.decode(node.binding.unwrap().token, Press::Press), Some(d::Action::Pages(action)));
        }
        assert!(!tree.nodes().iter().any(|node| node.styles.as_slice().contains(&look::RECOMMENDED)));
    }
}

#[test]
fn a_follow_merges_by_since_and_moves_last_when_marked() {
    use crate::{look, words::Times};
    use d::pages::{Act, needs};
    use f::needs::{FOLLOW_SHORT, approvals_with_follows, follow_need};
    use jig_client::contract::ObjectKey;
    use skein_lib::Wall;
    const COUNT: u32 = 1;
    const QUESTION: &str = "A question?";
    const APPROVAL: &str = "Approve A change on Forgejo";
    let mut root = fixture(QUESTION, false, COUNT, false, d::address::Filter::ALL);
    let follow = d::forge::approvals::FollowNeed { since: Wall::from_nanos(1), ..follow_need() };
    let approval = d::forge::approvals::Row { since: Wall::from_nanos(2), ..approval_row() };
    let task = follow.task.unwrap();
    approvals_with_follows(&mut root, &[approval], 0, &[follow]);
    let words = f::browser_words();
    for (marked, expected) in [(false, [QUESTION, FOLLOW_SHORT, APPROVAL]), (true, [QUESTION, APPROVAL, FOLLOW_SHORT])]
    {
        if marked {
            f::root_event(
                &mut root,
                d::Event::Act {
                    action: d::Action::Pages(Act::Needs(needs::Act::Later { object: ObjectKey::Task(task) })),
                },
            );
        }
        let tree = inbox_tree(&root, &words, &mut Times::new(BEFORE_DUE));
        let closed: Vec<_> = tree
            .nodes()
            .iter()
            .enumerate()
            .filter(|(_, node)| node.styles.as_slice().contains(&look::NEED_ROW))
            .map(|(index, _)| {
                let short = f::inbox::subtree(&tree, index)
                    .iter()
                    .position(|node| {
                        node.role == skein_ui::Role::Text && node.styles.as_slice().contains(&look::ASK_QUESTION)
                    })
                    .expect("closed row SHORT");
                String::from_utf8(f::node_text(&tree, index + short).into_vec()).unwrap()
            })
            .collect();
        assert_eq!(closed, expected, "closed row SHORTs, Later marked: {marked}");
        assert!(f::find(&tree, skein_ui::Role::Heading { level: 2 }, "Needs you · 3".as_bytes()).is_some());
    }
}

#[test]
fn a_follow_survives_only_its_project_or_unfiltered_needs() {
    use d::address::{Filter, Kind};
    use f::needs::{approvals_with_follows, follow_need};
    // Goal and milestone addresses use the same filter field even before the task is read.
    const GOAL: u64 = 10;
    const MILESTONE: u64 = 11;
    let row = follow_need();
    let member = Filter { project: Some(row.project), ..Filter::ALL };
    for (filter, count) in [
        (Filter::ALL, 1),
        (member, 1),
        (Filter { project: Some(f::PROJECT), ..Filter::ALL }, 0),
        (Filter { goal: Some(GOAL), ..member }, 0),
        (Filter { goal: Some(MILESTONE), ..member }, 0),
        (Filter { kind: Some(Kind::Question), ..member }, 0),
    ] {
        let mut root = f::needs::decided_fixture(filter, 0, false);
        approvals_with_follows(&mut root, &[], 0, core::slice::from_ref(&row));
        let inbox = root.pages().inbox().unwrap();
        let session = root.pages().needs();
        assert_eq!(session.all(inbox, root.forge().approvals()).len(), count, "{filter:?}");
    }
}

#[test]
fn opening_inbox_names_its_refusal_in_both_shells_and_heals() {
    use crate::{bindings::Bindings, forge_sign_in::Forges, pages::inbox, words::Times};
    use jig_client::{TooLarge, Up, contract as c};
    use skein_lib::Wall;
    use skein_ui::{Builder, Role};

    let mut page = f::ReadPage::new(d::Address::Inbox { filter: d::address::Filter::ALL });
    let watch = page.inbox.expect("inbox watch");
    let entries = page.root.pages().inbox().unwrap().entries;
    assert!(page.root.client().document(entries).unwrap().latest.is_none());
    page.up(Up::Watched {
        watch,
        event: c::WatchEvent::TooLarge {
            refused: TooLarge { field: "Charter.alternatives", bound: 16 },
            digest: Some([1; 32]),
        },
    });
    let draw = |root: &d::Domain, words: &crate::words::Words| {
        let mut b = Builder::new(&f::tree_limits());
        inbox::main(&mut b, root, words, &mut Bindings::new(128), 32, &mut Times::new(Wall::EPOCH), &Forges::new());
        b.finish()
    };
    let line = b"This couldn't be shown: it's too large to read.";
    let details = b"Needs you: Charter.alternatives passes its bound of 16.";
    let browser = draw(&page.root, &f::browser_words());
    assert!(f::find(&browser, Role::Status, line).is_some());
    let at = browser
        .nodes()
        .iter()
        .position(|node| node.role == Role::Disclosure && node.name.as_deref() == Some(b"Details"))
        .expect("refusal disclosure");
    let held = super::inbox::subtree(&browser, at);
    assert_eq!(f::nodes_text(held).as_ref(), details);
    let term = draw(&page.root, &f::words());
    let mut printed = skein_ui_text::Print::new(&f::tree_limits()).unwrap();
    skein_ui_text::render(&term, b"temper", None, &mut printed);
    let lines: Vec<_> = printed.text.as_slice().split(|byte| *byte == b'\n').collect();
    assert!(lines.windows(2).any(|pair| pair == [line.as_slice(), details.as_slice()]));
    assert!(f::find(&term, Role::Disclosure, b"Details").is_none());
    assert!(f::find(&term, Role::Paragraph, b"Updates: Charter.alternatives passes its bound of 16.").is_some());

    let entry = super::documents::entry(
        c::ObjectKey::Question { task: f::INBOX_TASK, message: f::INBOX_QUESTION },
        f::PROJECT,
        1,
        Wall::EPOCH,
        None,
    );
    let inbox = super::documents::inbox(
        skein_lib::List::from_boxed(Box::new([entry])),
        1,
        c::Count { value: 0, limited: false },
        0,
        false,
    );
    page.up(Up::Watched {
        watch,
        event: c::WatchEvent::Document { value: c::Delivery::Inbox(Box::new(inbox)), digest: [2; 32] },
    });
    page.collect();
    let read = page
        .reads
        .iter()
        .find(|(_, read)| *read == c::Read::Question { task: f::INBOX_TASK, message: f::INBOX_QUESTION })
        .expect("question read")
        .0;
    let question = c::Question {
        task: f::task::document().chip,
        from: None,
        message: f::INBOX_QUESTION,
        words: c::DocumentText::complete(c::Text::new(b"Which path?".as_slice().into(), 32).unwrap()),
        since: Wall::EPOCH,
        acts: skein_lib::List::with_capacity(0),
        ending: None,
    };
    page.answer(read, c::ReadResult::Value(c::ReadValue::Question(Box::new(question))));
    for (words, role) in [(f::browser_words(), Role::Status), (f::words(), Role::Paragraph)] {
        let tree = draw(&page.root, &words);
        assert!(f::find(&tree, role, line).is_none());
        assert!(skein_lib::bytes::find(&f::text(&tree), b"Which path?").is_some());
    }
}

fn release_approval() -> temper_client_protocol_wire::v1::ApprovalRow {
    use skein_lib::List;
    use temper_client_protocol_wire::v1 as w;
    w::ApprovalRow {
        task: 81,
        project: f::PROJECT,
        goal: None,
        forge: f::FORGE,
        kind: w::Kind::Github,
        owner: b"acme".as_slice().into(),
        name: b"shop".as_slice().into(),
        pull: 24,
        address: b"https://forge.example/acme/shop/pull/24".as_slice().into(),
        title: b"Release approval".as_slice().into(),
        since: 1_000_000_000,
        scope: f::PROJECT,
        rule: 4,
        role: 5,
        required: 2,
        counted: 1,
        sets: List::with_capacity(0),
        whole: true,
        yours: w::ApprovalYours::Counts,
        signed: List::with_capacity(0),
        can_sign: List::with_capacity(0),
        can_sign_more: 0,
        size: None,
        bound: None,
    }
}

#[test]
fn refused_approvals_leave_questions_and_updates_drawable_in_both_shells() {
    use jig_client::{Family, Up, contract as c};
    use skein_lib::{List, Wall};
    use skein_ui::Role;
    use temper_client_protocol_wire::{self as wire, v1 as w};

    let mut page = f::ReadPage::new(d::Address::Inbox { filter: d::address::Filter::ALL });
    let watch = page.approvals.expect("approvals watch");
    let entry = super::documents::entry(
        c::ObjectKey::Question { task: f::INBOX_TASK, message: f::INBOX_QUESTION },
        f::PROJECT,
        1,
        Wall::EPOCH,
        None,
    );
    page.deliver_inbox(super::documents::inbox(
        List::from_boxed(Box::new([entry])),
        1,
        c::Count { value: 0, limited: false },
        0,
        false,
    ));
    page.collect();
    let (read, _) = *page
        .reads
        .iter()
        .find(|(_, read)| *read == c::Read::Question { task: f::INBOX_TASK, message: f::INBOX_QUESTION })
        .expect("question read");
    page.answer(
        read,
        c::ReadResult::Value(c::ReadValue::Question(Box::new(c::Question {
            task: f::task::document().chip,
            from: None,
            message: f::INBOX_QUESTION,
            words: c::DocumentText::complete(c::Text::new(b"Which path?".as_slice().into(), 32).unwrap()),
            since: Wall::EPOCH,
            acts: List::with_capacity(0),
            ending: None,
        }))),
    );
    let approval = release_approval();
    let deliver = |digest| Up::FamilyDelivered {
        watch,
        digest,
        record: Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::approvals(&w::Approvals {
                rows: List::from_boxed(Box::new([approval.clone()])),
                more: 0,
                follows: List::with_capacity(0),
            }),
        },
    };
    let draw =
        |root: &d::Domain, w: &crate::words::Words| inbox_tree(root, w, &mut crate::words::Times::new(Wall::EPOCH));
    let shows = |tree: &skein_ui::Tree, text| skein_lib::bytes::find(&f::text(tree), text).is_some();
    let notice = b"This couldn't be shown: it's too large to read.";
    let details = b"Needs you: Owned.record passes its bound of 16.";
    page.up(deliver([2; 32]));
    assert!(shows(&draw(&page.root, &f::browser_words()), b"Release approval"));
    page.up(f::oversized_family(watch, 16));
    assert_eq!(page.root.forge().approvals().rows()[0].title.as_ref(), b"Release approval");
    for (words, role) in [(f::browser_words(), Role::Status), (f::words(), Role::Paragraph)] {
        let tree = draw(&page.root, &words);
        assert!(f::find(&tree, role, notice).is_some());
        assert!(shows(&tree, details));
        assert!(!shows(&tree, b"Release approval"));
        assert!(shows(&tree, b"Which path?"));
        if words.shell == crate::words::Shell::Terminal {
            assert!(f::find(&tree, Role::Heading { level: 2 }, b"Updates").is_some());
        }
    }
    page.up(deliver([3; 32]));
    let tree = draw(&page.root, &f::browser_words());
    assert!(shows(&tree, b"Release approval"));
    assert!(!shows(&tree, notice));
}

#[test]
fn need_focus_rings_the_question_row_and_its_open_card_not_the_other_message() {
    use d::pages::{Act, needs};
    use jig_client::contract::ObjectKey;
    use skein_ui::Role;
    use temper_client_protocol_wire::v1 as w;
    let (mut root, forges) = f::needs::questions_with_forges();
    let inbox = root.pages().inbox().unwrap();
    let first = inbox.rows.get(0).unwrap().card_key();
    let second = inbox.rows.get(1).unwrap().card_key();
    let ObjectKey::Question { task, message } = first else { panic!("a question") };
    assert_ne!(first, second);
    f::playground::focus(&mut root, &f::needs::limits(), forges, w::TourFocus::Need(w::TourNeed { task, message }));
    let browser = f::browser_words();
    f::root_event(
        &mut root,
        d::Event::Act { action: d::Action::Pages(Act::Needs(needs::Act::Open { object: first })) },
    );
    let (tree, bindings) = draw_inbox(&root, &browser, &mut crate::words::Times::new(f::NOW));
    let mut rings = 0_u32;
    for node in tree.nodes() {
        if !node.styles.as_slice().contains(&crate::look::PLAYGROUND_RING) {
            continue;
        }
        rings = rings.checked_add(1).unwrap();
        if node.styles.as_slice().contains(&crate::look::NEED_ROW) {
            assert_eq!(
                bindings.decode(node.binding.unwrap().token, skein_ui::Act::Press),
                Some(d::Action::Pages(Act::Needs(needs::Act::Open { object: first })))
            );
        } else {
            assert!(node.styles.as_slice().contains(&crate::look::ASK));
            assert_eq!(node.role, Role::Form);
        }
    }
    assert_eq!(rings, 2);
}
