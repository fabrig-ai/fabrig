//! Talk frames and prompts (client/tui/pages/talk.md, 1).
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary state tests inspect text and collect frame diagnostics"
)]
use super::{chat, fixtures as f, goldens, launchpad};
use crate::{
    Event, Own, Scheme, Told, Tui,
    view::{self, foot},
};
use jig_client::contract as c;
use skein_lib::{List, Queue, Wall};
use skein_ui::Role;
use skein_ui_screen::{Focus, Size};
use temper_client_domain::{self as d, Address, Domain};

const WALL: Wall = Wall::from_nanos(9 * 60_000_000_000);
fn build(root: &Domain, tui: &Tui) -> crate::View {
    let mut view = f::view();
    crate::build(&mut view, tui, root, WALL, &mut Queue::uncapped());
    view
}
fn text(view: &crate::View) -> String {
    let mut out = String::new();
    for node in view.tree().nodes() {
        if node.role == Role::Paragraph || node.role == (Role::Heading { level: 1 }) {
            out.push_str(core::str::from_utf8(&f::text(view.tree(), node)).unwrap());
            out.push('\n');
        }
    }
    out
}
#[test]
fn the_talk_head_conversation_and_quiet_line_follow_its_facts() {
    for (case, period, now, conversation, cost) in [
        ("open", "this week 49 of 60", true, true, true),
        ("period", "this period 49 of 60", true, true, true),
        ("no Now", "this week 49 of 60", false, true, true),
        ("closed", "this week 49 of 60", true, false, false),
        ("unknown cost", "this week 49 of 60", true, true, false),
    ] {
        let root = chat::talk_root(case);
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Size { columns: 80 });
        // The quiet line is read with the role's choices set aside.
        tui.step(Told::ReplyAside { turn: chat::REPLY_TURN });
        let head = view::talk::read(&root, &tui, &f::words()).unwrap();
        let tail = if case == "period" { " · Hello's triager" } else { "" };
        assert_eq!(
            core::str::from_utf8(&head.line).unwrap(),
            format!(" · a standing role · owns vsr-rs{tail} · {period}")
        );
        let part = foot::read(&root, &tui, &f::words(), WALL);
        assert!(part.rule.is_none(), "{case}: the rule has no title");
        assert_eq!(
            part.talk_session.as_deref(),
            if conversation {
                Some(if cost { "this session 9 min · 42".as_bytes() } else { b"this session 9 min" })
            } else {
                None
            },
            "{case}"
        );
        assert_eq!(part.state.as_ref(), "● Live".as_bytes());
        assert_eq!(part.style, crate::look::LIVE);
        assert!(part.closed.is_none(), "no model picker");
        let placeholder = core::str::from_utf8(&part.composer.as_ref().unwrap().placeholder).unwrap();
        assert_eq!(
            placeholder,
            if conversation {
                "Reply, or ← to leave. Porter writes its Now when you go."
            } else {
                "Talk to Porter, or ← to go back."
            }
        );
        let view = build(&root, &tui);
        let shown = text(&view);
        assert!(shown.contains("temper · Hello · talking with Porter"), "{case}: {shown}");
        assert!(
            shown.contains(&format!("Porter · a standing role · owns vsr-rs · {period}")) || case == "period",
            "{case}: {shown}"
        );
        if case == "period" {
            assert!(shown.contains("Hello's triager · this period"), "{shown}");
        }
        assert_eq!(shown.contains("Its Now, 06:58:"), now, "{case}: {shown}");
        assert!(!shown.contains("Earlier activity") || case == "unknown cost", "{case}: {shown}");
        assert_eq!(shown.contains("Fine. From now on"), conversation, "{case}: {shown}");
        let (left, right) = f::bottom_halves(view.tree());
        assert_eq!(f::text(view.tree(), left).as_ref(), "● Live · Hello · Porter".as_bytes());
        assert_eq!(f::text(view.tree(), right).as_ref(), part.talk_session.as_deref().unwrap_or_default());
        assert_eq!(f::find(view.tree(), Role::Text, "● Live".as_bytes()).styles.as_slice(), &[crate::look::LIVE]);
        let field = f::find(view.tree(), Role::TextArea, b"Message");
        assert_eq!(field.placeholder.as_deref(), Some(placeholder.as_bytes()));
        assert_eq!(crate::back(&view, field.id, 0), Some(Event::Leave));
        assert_eq!(crate::escape(&view), None);
        assert_eq!(
            crate::offered(&root, &f::words()).as_ref(),
            &[
                d::pages::terminal::Command::New,
                d::pages::terminal::Command::Chats,
                d::pages::terminal::Command::Help,
                d::pages::terminal::Command::Exit
            ]
        );
        assert_eq!(crate::offered_own(&root, &tui).as_ref(), &[Own::Open, Own::Tell, Own::Theme]);
        assert_eq!(crate::focus(&view), Some(b"http://127.0.0.1:8367/projects/1/team?role=2".as_slice()));
    }
    let (mut root, _) = f::live(Some(f::me(&[b"Hello"])));
    f::event(&mut root, d::Event::Went { place: d::Place::Address(Address::Talk { project: 1, task: 7 }) });
    let shown = text(&build(&root, &Tui::new(f::ADDRESS)));
    assert!(shown.contains("talking with role T7"), "{shown}");
}
#[test]
fn a_talk_keeps_only_its_own_run_times() {
    let root = chat::talk_root("open");
    let view = build(&root, &Tui::new(f::ADDRESS));
    let shown = text(&view);
    let (reply, after) = shown.split_once("Worked for 18 s · 00:00").unwrap();
    assert!(reply.contains("That's a rule for every port."), "{shown}");
    assert!(!reply.contains("Worked for") && !after.contains("Worked for"), "{shown}");
}

#[test]
fn talk_budget_figures_leave_no_separator_when_hidden() {
    // Wide enough for the period wording and triager without elision.
    const COLUMNS: u16 = 120;
    for (case, budgets, heading, session) in [
        (
            "open",
            c::Budgets::On,
            "Porter · a standing role · owns vsr-rs · this week 49 of 60",
            "this session 9 min · 42",
        ),
        ("open", c::Budgets::Off, "Porter · a standing role · owns vsr-rs", "this session 9 min"),
        (
            "period",
            c::Budgets::On,
            "Porter · a standing role · owns vsr-rs · Hello's triager · this period 49 of 60",
            "this session 9 min · 42",
        ),
        ("period", c::Budgets::Off, "Porter · a standing role · owns vsr-rs · Hello's triager", "this session 9 min"),
    ] {
        let root = f::talk_root_with_budgets(case, &[], budgets);
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Size { columns: COLUMNS });
        tui.step(Told::ReplyAside { turn: chat::REPLY_TURN });
        let view = build(&root, &tui);
        assert!(text(&view).lines().any(|line| line == heading), "{case}, {budgets:?}: {heading}");
        let (_, right) = f::bottom_halves(view.tree());
        assert_eq!(f::text(view.tree(), right).as_ref(), session.as_bytes());
    }
}

#[test]
fn open_and_unopened_talks_end_with_the_working_rows_blank_without_a_stop_hint() {
    use f::conversation::{Input, root, task};
    let tui = Tui::new(f::ADDRESS);
    for (open, expected) in [(true, "✦ Working · 0 s"), (false, "")] {
        let mut role = task();
        role.talk = open.then_some(c::Talk { party: 73, opened: f::NOW, last: f::NOW });
        role.acts = List::from_boxed(Box::new([c::Offered {
            act: c::ActKind::Stop,
            admission: c::Admission::Allowed,
            effect: None,
        }]));
        let root = root(&Input { talk: true, working: true, task: Some(Box::new(role)), ..Input::empty() });
        let view = build(&root, &tui);
        let tree = view.tree();
        assert!(!tree.nodes().iter().any(|node| node.region == Some(crate::look::WORKING)));
        let main = tree.nodes().iter().find(|node| node.role == Role::Main).unwrap();
        let start = f::index(tree, main.id);
        let body = &tree.nodes()[start..start + usize::try_from(main.size).unwrap()];
        let mut rows = body.iter().rev().filter(|node| node.role == Role::Paragraph);
        assert_eq!(f::text(tree, rows.next().unwrap()).as_ref(), expected.as_bytes());
        if open {
            assert!(f::text(tree, rows.next().unwrap()).is_empty());
        }
        assert_eq!(crate::escape(&view), None);
    }
}

#[test]
fn the_roles_reply_choices_win_over_a_proposal_without_a_document() {
    let root = chat::talk_root("proposal");
    let tui = Tui::new(f::ADDRESS);
    let view = build(&root, &tui);
    assert_eq!(crate::reply_number(&view, b"1"), Some(Event::Answer { words: b"Yes, add it".as_slice().into() }));
    assert_eq!(crate::escape(&view), Some(Event::ReplyAside { turn: chat::REPLY_TURN }));
    assert!(root.pages().chat().unwrap().draft.is_none());
    let mut tui = tui;
    tui.step(Told::ThemeList { open: true });
    let view = build(&root, &tui);
    assert_eq!(crate::escape(&view), Some(Event::Theme { choice: None }));
    assert_eq!(crate::reply_number(&view, b"1"), None, "a command list wins over choices");
}
#[test]
fn a_proposal_is_accepted_or_set_aside_for_that_card() {
    let root = chat::talk_root("proposal");
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::ReplyAside { turn: chat::REPLY_TURN });
    let part = foot::read(&root, &tui, &f::words(), WALL);
    let list = part.list.unwrap();
    assert_eq!(list.head.as_deref(), Some(b"Use plain conditions".as_slice()));
    let object = c::ObjectKey::Proposal(c::ProposalKey { proposer: c::Proposer::Party(11), number: 13 });
    assert_eq!(list.items[0].name.as_ref(), b"1. Accept it");
    assert_eq!(list.items[0].event, Event::Accept { object, revision: None });
    assert_eq!(list.items[1].name.as_ref(), b"2. Not now");
    assert_eq!(list.items[1].event, Event::Aside { object });
    assert_eq!(crate::escape(&build(&root, &tui)), Some(Event::Aside { object }));
    tui.step(Told::ProposalAside { object });
    assert!(foot::read(&root, &tui, &f::words(), WALL).list.is_none());
    tui.step(Told::Went);
    assert!(tui.proposal_aside(&object), "returning never raises that card again");
}
#[test]
fn talk_lists_roles_in_team_order_with_areas_or_now() {
    let root = launchpad::team::root(launchpad::team::Fixture {
        roles: Some(&[b"Prover", b"Triager"]),
        areas: true,
        you: true,
    });
    let mut tui = Tui::new(f::ADDRESS);
    assert!(crate::offered_own(&root, &tui).windows(2).any(|items| items == [Own::Talk, Own::Ask]));
    let view = build(&root, &tui);
    assert!(view.tree().nodes().iter().any(|node| {
        node.role == Role::Item
            && f::text(view.tree(), node)
                .strip_prefix(b"/talk ")
                .is_some_and(|description| description.trim_ascii_start() == b"a role, about its area")
    }));
    tui.step(Told::TalkList { open: true });
    let list = foot::read(&root, &tui, &f::words(), WALL).list.unwrap();
    assert_eq!(list.head.as_deref(), Some(b"Talk with a role on Hello".as_slice()));
    assert_eq!(list.items[0].name.as_ref(), b"Prover");
    assert_eq!(list.items[0].words.as_ref(), b"tests");
    assert_eq!(list.items[1].name.as_ref(), b"Triager");
    assert_eq!(list.items[1].words.as_ref(), b"NOW LINE");
    assert_eq!(
        list.items[0].event,
        Event::Act { act: d::pages::Act::Go { address: Address::Talk { project: 1, task: 40 } } }
    );
    assert_eq!(crate::escape(&build(&root, &tui)), Some(Event::Dismiss));
}
#[test]
fn the_talks_are_their_goldens() {
    let root = chat::talk_root("open");
    let rows = [
        (
            "talk-80x24-dark",
            Scheme::Dark,
            Size { columns: 80, rows: 24 },
            include_bytes!("golden/talk-80x24-dark.txt").as_slice(),
        ),
        (
            "talk-80x24-light",
            Scheme::Light,
            Size { columns: 80, rows: 24 },
            include_bytes!("golden/talk-80x24-light.txt").as_slice(),
        ),
        (
            "talk-110x32-dark",
            Scheme::Dark,
            Size { columns: 110, rows: 32 },
            include_bytes!("golden/talk-110x32-dark.txt").as_slice(),
        ),
    ];
    let mut views = List::uncapped();
    for (_, _, size, _) in &rows {
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Size { columns: size.columns });
        let mut part = view::chat::read(&root, &tui, &f::words(), WALL);
        part.head.as_mut().unwrap().project = b"vsr-rs".as_slice().into();
        let mut footer = foot::read(&root, &tui, &f::words(), WALL);
        footer.project = Some(b"vsr-rs".as_slice().into());
        // Use the chat tree's Markdown depth so the numbered list is parsed as one block.
        let mut view = chat::view();
        view::signed(
            &mut view,
            &view::Signed { body: view::Body::Chat(part), foot: footer },
            &root,
            &mut Queue::uncapped(),
        );
        views.push(view).unwrap();
    }
    let checks: Vec<_> = rows
        .iter()
        .zip(&views)
        .map(|((name, scheme, size, want), view)| goldens::Golden {
            name,
            tree: view.tree(),
            scheme: *scheme,
            background: Some(crate::theme::palette(*scheme)[0].1),
            size: *size,
            focus: Focus::default(),
            want,
        })
        .collect();
    goldens::check(&checks);
}

#[test]
fn a_named_talk_head_and_its_page_use_the_origin() {
    let root = chat::talk_root("open");
    let tui = Tui::new(&super::origin::named(443));
    let view = build(&root, &tui);
    assert_eq!(f::find(view.tree(), Role::Text, b"dev.fabrig.ai").styles.as_slice(), &[crate::look::ADDRESS]);
    assert_eq!(crate::focus(&view), Some(b"https://dev.fabrig.ai/projects/1/team?role=2".as_slice()));
}
