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
use skein_ui_screen::{Focus, Frame, Size, render};
use temper_client_domain::{self as d, Address, Domain};

const WALL: Wall = Wall::from_nanos(9 * 60_000_000_000);
const FULL: Size = Size { columns: 80, rows: 24 }; // The talk's review size.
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
        let head = view::talk::read(&root, &f::words()).unwrap();
        let tail = if case == "period" { " · Hello's triager" } else { "" };
        assert_eq!(
            core::str::from_utf8(&head.line).unwrap(),
            format!(" · a standing role · owns vsr-rs{tail} · {period}")
        );
        let part = foot::read(&root, &tui, &f::words(), WALL);
        let foot::RuleKind::Talk = part.rule.as_ref().unwrap().kind else { panic!("expected a talk rule") };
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
                "Reply, or ← to leave. Porter updates its status when you go."
            } else {
                "Talk to Porter, or ← to go back."
            }
        );
        let view = build(&root, &tui);
        let shown = text(&view);
        assert!(shown.contains("talking with Porter on 127.0.0.1:8367"), "{case}: {shown}");
        assert!(!view.tree().nodes().iter().any(|node| node.region == Some(crate::look::TOP)));
        assert!(
            shown.contains(&format!("Porter · a standing role · owns vsr-rs · {period}")) || case == "period",
            "{case}: {shown}"
        );
        if case == "period" {
            assert!(shown.contains("Hello's triager · this period"), "{shown}");
        }
        assert_eq!(shown.contains("Status, 06:58:"), now, "{case}: {shown}");
        assert!(!shown.contains("Earlier activity") || case == "unknown cost", "{case}: {shown}");
        assert_eq!(shown.contains("Fine. From now on"), conversation, "{case}: {shown}");
        let (left, right) = f::bottom_halves(view.tree());
        assert_eq!(f::text(view.tree(), left).as_ref(), "● Live · Hello · Porter".as_bytes());
        assert_eq!(f::text(view.tree(), right).as_ref(), part.talk_session.as_deref().unwrap_or_default());
        assert_eq!(f::find(view.tree(), Role::Text, "● Live".as_bytes()).styles.as_slice(), &[crate::look::LIVE]);
        let field = f::find(view.tree(), Role::TextArea, b"Message");
        assert_eq!(field.placeholder.as_deref(), Some(placeholder.as_bytes()));
        assert_eq!(crate::back(&view, field.id, 0), Some(Event::Leave));
        assert_eq!(view.ctrl_b_back(field.id), Some(Event::Leave));
        assert_eq!(crate::escape(&view), None);
        assert_eq!(
            crate::offered(&root, &f::words()).as_ref(),
            &[d::pages::terminal::Command::New, d::pages::terminal::Command::Help, d::pages::terminal::Command::Exit]
        );
        assert_eq!(crate::offered_own(&root, &tui).as_ref(), &[Own::Open, Own::Theme]);
        assert_eq!(crate::focus(&view), Some(b"http://127.0.0.1:8367/Hello/team?role=2".as_slice()));
    }
    let (mut root, _) = f::live(Some(f::me(&[b"Hello"])));
    f::event(&mut root, d::Event::Went { place: d::Place::Address(Address::Talk { project: 1, task: 7 }) });
    let shown = text(&build(&root, &Tui::new(f::ADDRESS)));
    assert!(shown.contains("talking with role T7 on 127.0.0.1:8367"), "{shown}");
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
fn a_talk_parked_without_reply_shows_its_end() {
    let root = chat::talk_root("parked without a reply");
    let view = build(&root, &Tui::new(f::ADDRESS));
    let shown = text(&view);
    let ending = "⏸ Stopped without replying. Send anything to carry on.";
    assert!(shown.contains(ending), "{shown}");
    assert!(!shown.contains("Worked for"), "{shown}");
    assert_eq!(f::find(view.tree(), Role::Paragraph, ending.as_bytes()).styles.as_slice(), &[crate::look::HINT]);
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
    let mut root = launchpad::team::root(launchpad::team::Fixture {
        roles: Some(&[b"Prover", b"Triager"]),
        areas: true,
        you: true,
    });
    let mut tui = Tui::new(f::ADDRESS);
    assert!(crate::offered_own(&root, &tui).windows(2).any(|items| items == [Own::Talk, Own::Ask]));
    launchpad::slash_words(&mut root);
    let view = build(&root, &tui);
    let command = f::find(view.tree(), Role::MenuItem, b"/talk");
    assert_eq!(command.description.as_deref(), Some(b"A role, about its area".as_slice()));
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
        ("talk-80x24-dark", Scheme::Dark, FULL, include_bytes!("golden/talk-80x24-dark.txt").as_slice()),
        ("talk-80x24-light", Scheme::Light, FULL, include_bytes!("golden/talk-80x24-light.txt").as_slice()),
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
        let part = view::chat::read(&root, &tui, &f::words(), WALL);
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
fn a_named_talk_rule_and_its_page_use_the_origin() {
    use crate::look;
    let root = chat::talk_root("open");
    let tui = Tui::new(&super::origin::named(443));
    let view = build(&root, &tui);
    for (words, paint) in
        [("talking with ", look::HINT), ("Porter", look::NAME), (" on ", look::HINT), ("dev.fabrig.ai", look::ADDRESS)]
    {
        // The name also appears in the head; only its rule part aligns to the end.
        assert!(
            view.tree().nodes().iter().any(|node| {
                node.role == Role::Text
                    && node.styles.as_slice() == [paint, look::RULE_TITLE]
                    && f::text(view.tree(), node).as_ref() == words.as_bytes()
            }),
            "missing rule part {words:?}"
        );
    }
    assert_eq!(crate::focus(&view), Some(b"https://dev.fabrig.ai/Hello/team?role=2".as_slice()));
}

fn frame(view: &crate::View, size: Size, focus: &mut Focus) -> String {
    let mut frame = Frame::new(size);
    render(view.tree(), &crate::theme(Scheme::Dark, None), size, focus, &mut frame);
    String::from_utf8(frame.print().into_vec()).unwrap()
}

#[test]
fn a_talk_rule_drops_the_place_before_the_whole_title() {
    // A title uses its display width plus six columns (skein's ui/screen.md, 5.2).
    const WITH_PLACE: u16 = 42; // "talking with Porter on dev.fabrig.ai" is 36 columns.
    const WITHOUT_PLACE: u16 = 25; // "talking with Porter" is 19 columns.
    let root = chat::talk_root("open");
    let mut tui = Tui::new(&super::origin::named(443));
    for (columns, title) in [
        (WITH_PLACE, "talking with Porter on dev.fabrig.ai ──"),
        (WITH_PLACE - 1, "talking with Porter ──"),
        (WITHOUT_PLACE, "talking with Porter ──"),
        (WITHOUT_PLACE - 1, ""),
    ] {
        tui.step(Told::Size { columns });
        let view = build(&root, &tui);
        let printed = frame(&view, Size { columns, ..FULL }, &mut Focus::default());
        let rule = printed.lines().find(|line| line.starts_with('─')).unwrap();
        assert_eq!(rule.trim_start_matches('─').trim_start(), title, "{columns} columns: {rule}");
    }
}

#[test]
fn a_long_role_name_is_cut_only_in_its_rule() {
    use f::conversation::{Input, root, task, text};
    let mut role = task();
    role.chip.title = c::DocumentText::complete(text(b"Porter of the replication lab"));
    let root = root(&Input { talk: true, task: Some(Box::new(role)), ..Input::empty() });
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Boxed);
    let view = build(&root, &tui);
    let shown = self::text(&view);
    assert!(shown.contains("Porter of the replication lab · a standing role"), "{shown}");
    assert!(shown.contains("talking with Porter of the… on box"), "{shown}");
}

#[test]
fn the_head_scrolls_with_the_conversation_but_the_rule_stays() {
    // Short enough that the box and choices leave only six rows of the transcript.
    const SHORT: Size = Size { columns: FULL.columns, rows: 12 };
    let root = chat::talk_root("open");
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: SHORT.columns });
    let view = build(&root, &tui);
    let mut focus = Focus { ended: root.pages().chat().unwrap().to_end(), ..Focus::default() };
    let start = frame(&view, SHORT, &mut focus);
    let mut rows = start.lines();
    assert_eq!(rows.next(), Some("Porter · a standing role · owns vsr-rs · this week 49 of 60"));
    assert_eq!(rows.next(), Some("Status, 06:58: two landings behind; porting the witness catch-up check, waiting…"));
    assert_eq!(rows.next(), Some(""));
    assert!(rows.next().unwrap().starts_with("❯ Fine. From now on"));

    focus.follow = true;
    let end = frame(&view, SHORT, &mut focus);
    assert!(end.lines().next().unwrap().starts_with("❯ Fine. From now on"), "{end}");
    assert!(!end.contains("a standing role") && !end.contains("Status,"), "{end}");
    assert!(end.contains("talking with Porter on 127.0.0.1:8367 ──"), "{end}");
}

const HEADLINE: &str = "Waiting for CI before handing the fix back to the area owner";
const LEGACY_WORD: &str = "waiting ";
const LEGACY_WORDS: usize = 64; // 512 bytes, the old activity line bound.

#[test]
fn status_updates_are_quiet_rows_and_the_open_note_keeps_its_body() {
    use f::conversation::{ATTEMPT, Input, call, line, root, task, text, turn, words};
    const WIDE: Size = Size { columns: 96, rows: 24 };
    const BODY_TAIL: &str = "handoff-checklist";
    let detail = format!("{}{BODY_TAIL}", "review notes ".repeat(16));
    let input = format!(
        r#"{{"scope":{{"kind":"goal","project":1,"goal":2}},"description":"now","body":"{HEADLINE}\n{detail}"}}"#
    );
    let mut write_status = call(1, b"note", input.as_bytes(), false);
    if let c::Block::Call(call) = &mut write_status {
        call.outcome = Some(text(b"Wrote note 12 revision 3, 2 lines"));
    }
    let mut said = words(c::Requester::Person(73), b"What's the status?");
    said.source.position = 2;
    let mut called = turn(&[write_status]);
    called.source.position = 3;
    let legacy = LEGACY_WORD.repeat(LEGACY_WORDS);
    let mut role = task();
    role.talk = Some(c::Talk { party: 73, opened: Wall::EPOCH, last: Wall::EPOCH });
    let root = root(&Input {
        talk: true,
        task: Some(Box::new(role)),
        rows: Box::new([
            line(1, c::Activity::TalkOpened { party: 73 }),
            said,
            called,
            line(4, c::Activity::NowWritten { attempt: ATTEMPT, line: text(HEADLINE.as_bytes()) }),
            line(5, c::Activity::NowWritten { attempt: ATTEMPT, line: text(legacy.as_bytes()) }),
        ]),
        ..Input::empty()
    });
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: WIDE.columns });
    let short = format!("↻ Updated its status: {HEADLINE}");
    let long = format!("↻ Updated its status: {}waiting…", LEGACY_WORD.repeat(8));
    for calls in [false, true] {
        if calls {
            tui.step(Told::Calls);
        }
        let view = build(&root, &tui);
        let output = frame(&view, WIDE, &mut Focus::default());
        let statuses: Vec<_> = output.lines().filter(|row| row.contains("Updated its status")).collect();
        assert_eq!(statuses, [short.as_str(), long.as_str()], "{output}");
        for row in [&short, &long] {
            let node = view
                .tree()
                .nodes()
                .iter()
                .find(|node| node.role == Role::Paragraph && f::text(view.tree(), node).as_ref() == row.as_bytes());
            assert_eq!(node.unwrap().styles.as_slice(), &[crate::look::HINT]);
        }
        assert_eq!(output.contains(BODY_TAIL), calls, "{output}");
        assert_eq!(
            view.tree()
                .nodes()
                .iter()
                .any(|node| { node.role == Role::Text && f::text(view.tree(), node).as_ref() == detail.as_bytes() }),
            calls,
            "the complete note body belongs only to its expanded call"
        );
        if calls {
            let before_status = output.split_once(&short).unwrap().0;
            assert!(before_status.contains("▸ note") && before_status.contains(BODY_TAIL), "{output}");
        }
    }
}

// Short enough to hide earlier replies, but with room to page back inside them.
const BACK: Size = Size { columns: 80, rows: 9 };
const EARLIER: &[u8] = b"earlier";
const OLDEST: &[u8] = b"oldest";

fn history_reply(position: u64, reply: &[u8]) -> c::DecodedActivityLine {
    let mut row = f::conversation::turn(&[c::Block::Text(f::conversation::text(reply))]);
    let attempt = f::conversation::ATTEMPT;
    let turn = u32::try_from(position).unwrap();
    row.source.position = position;
    row.source.line = c::Activity::Turn { reply: position, attempt, turn, read: None };
    row.decoded.as_mut().unwrap().name.number = turn;
    row
}

fn open_in_three_pages(view: &mut crate::View, at_start: bool) -> (Domain, skein_lib::Token, Focus, String) {
    use f::conversation::{Input, activity_read, chat_limits, line, reply_activity, root_watching, task};
    let mut role = task();
    role.talk = Some(c::Talk { party: 73, opened: f::NOW, last: f::NOW });
    let input = Input {
        talk: true,
        hold_activity: true,
        task: Some(Box::new(role)),
        rows: Box::new([
            history_reply(8, b"Next to last reply"),
            history_reply(
                9,
                b"Final reply has enough words to wrap at this width: its second row is still the newest.",
            ),
        ]),
        ..Input::empty()
    };
    let (mut root, watches) = root_watching(&input, chat_limits());
    let tui = back_tui();
    let mut focus = Focus { follow: true, ..Focus::default() };
    let waiting = back_frame(view, &root, &tui, &mut focus);
    assert!(waiting.contains("a standing role") && waiting.contains("Reply"), "{waiting}");
    let out = reply_activity(&mut root, watches.activity.unwrap(), input.rows, Some(EARLIER));
    assert_eq!(back_frame(view, &root, &tui, &mut focus), waiting);
    let out = reply_activity(
        &mut root,
        activity_read(out, EARLIER),
        Box::new([history_reply(6, b"Middle reply"), history_reply(7, b"Later reply")]),
        Some(OLDEST),
    );
    assert_eq!(back_frame(view, &root, &tui, &mut focus), waiting);

    let (rows, before): (Box<[_]>, _) = if at_start {
        (
            Box::new([
                history_reply(2, b"Before the talk opened"),
                line(3, c::Activity::TalkOpened { party: 73 }),
                history_reply(5, b"First held reply"),
            ]),
            None,
        )
    } else {
        // The third page repeats its incoming cursor, so the opening ends here.
        (Box::new([history_reply(5, b"First held reply")]), Some(OLDEST))
    };
    reply_activity(&mut root, activity_read(out, OLDEST), rows, before);
    let end = back_frame(view, &root, &tui, &mut focus);
    (root, watches.task.unwrap(), focus, end)
}

fn back_frame(view: &mut crate::View, root: &Domain, tui: &Tui, focus: &mut Focus) -> String {
    crate::build(view, tui, root, WALL, &mut Queue::uncapped());
    frame(view, BACK, focus)
}

fn back_tui() -> Tui {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: BACK.columns });
    tui
}

#[test]
fn a_talk_opens_once_at_the_end_after_three_pages() {
    let (root, _, focus, end) = open_in_three_pages(&mut f::view(), true);
    assert!(end.contains("Final reply") && end.contains("the newest."), "{end}");
    assert!(!end.contains("First held reply"), "{end}");
    assert!(focus.follow);
    let start = frame(&build(&root, &back_tui()), FULL, &mut Focus::default());
    assert!(start.contains("First held reply") && !start.contains("Before the talk opened"), "{start}");
}

#[test]
fn a_talk_read_back_keeps_its_top_line_across_activity_and_now_reads() {
    use f::conversation::{activity_read, line, reply_activity};
    let view = &mut f::view();
    let (mut root, watch, mut focus, end) = open_in_three_pages(view, false);
    let tui = back_tui();
    let mut task = root.pages().chat().unwrap().task(root.client()).unwrap().clone();
    deliver_task(&mut root, watch, &task);
    let read = activity_read(older(&mut root), OLDEST);
    reply_activity(&mut root, read, Box::new([history_reply(5, b"First held reply")]), Some(OLDEST));
    assert_eq!(back_frame(view, &root, &tui, &mut focus), end);

    // Page Up keeps the composer focused and moves the scroll by one page.
    focus.follow = false;
    focus.scroll = focus.scroll.saturating_sub(u32::from(focus.rows.saturating_sub(1).max(1)));
    let page = back_frame(view, &root, &tui, &mut focus);
    let line_at_top = page.lines().next().unwrap();
    assert!(line_at_top.starts_with("✦ "), "{page}");
    let scroll = focus.scroll;
    let read = activity_read(older(&mut root), OLDEST);
    reply_activity(
        &mut root,
        read,
        Box::new([line(3, c::Activity::TalkOpened { party: 73 }), history_reply(4, b"One reply earlier")]),
        None,
    );
    let prepended = back_frame(view, &root, &tui, &mut focus);
    assert_eq!(prepended.lines().next(), Some(line_at_top));
    assert!(focus.scroll > scroll);

    task.last_activity = WALL;
    let out = deliver_task(&mut root, watch, &task);
    answer_now(&mut root, out, None);
    let status = back_frame(view, &root, &tui, &mut focus);
    assert_eq!(status.lines().next(), Some(line_at_top));
    assert_eq!(status, prepended, "the status row is above this window");
    assert!(frame(&build(&root, &tui), FULL, &mut Focus::default()).contains("Status, 00:09: NOW LINE"));

    task.last_activity = Wall::from_nanos(WALL.as_nanos().checked_add(1).unwrap());
    let out = deliver_task(&mut root, watch, &task);
    answer_now(&mut root, out, None);
    assert_eq!(back_frame(view, &root, &tui, &mut focus), status);
}

fn older(root: &mut Domain) -> Queue<d::Request> {
    chat::chat_event(root, d::Event::Act { action: d::Action::Pages(d::pages::Act::Older) })
}

fn deliver_task(root: &mut Domain, watch: skein_lib::Token, task: &c::Task) -> Queue<d::Request> {
    chat::chat_event(
        root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: jig_client::Up::Watched {
                    watch,
                    event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(task.clone()))),
                },
            },
        },
    )
}

fn answer_now(root: &mut Domain, mut out: Queue<d::Request>, status: Option<(&[u8], Option<Wall>)>) {
    use jig_client::{Down, Readable, UnlinkedRequest, Up};
    let (read, scope) = loop {
        if let d::Request::Unlinked {
            request:
                UnlinkedRequest::Down {
                    down:
                        Down::Read {
                            read,
                            what: Readable::Jig(c::Read::Notes { scope: scope @ c::NoteScope::Task { .. }, .. }),
                        },
                },
        } = out.pop().expect("the changed task triggers a Now read")
        {
            break (read, scope);
        }
    };
    let mut page = launchpad::team::now(scope);
    let note = page.rows.get_mut(0).unwrap();
    note.changed = Some(WALL);
    if let Some((body, changed)) = status {
        note.body = c::DocumentText::complete(f::conversation::text(body));
        note.changed = changed;
    }
    chat::chat_event(
        root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: Up::ReadDone {
                    read,
                    result: jig_client::Readout::Jig(c::ReadResult::Value(c::ReadValue::Notes(Box::new(page)))),
                },
            },
        },
    );
}

#[test]
fn a_refreshed_now_replaces_only_the_heads_second_row() {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns: FULL.columns });
    let long = format!("Status, 00:09: {}waiting…", LEGACY_WORD.repeat(7));
    for (headline, at, expected) in [
        (HEADLINE.to_owned(), None, format!("Status: {HEADLINE}")),
        (LEGACY_WORD.repeat(LEGACY_WORDS), Some(WALL), long),
    ] {
        let (mut root, watches) = f::talk_watching("open", &[], c::Budgets::On);
        let before = frame(&build(&root, &tui), FULL, &mut Focus::default());
        let body = format!("{headline}\nNot the headline");
        let mut task = root.pages().chat().unwrap().task(root.client()).unwrap().clone();
        task.last_activity = WALL;
        let out = deliver_task(&mut root, watches.task.unwrap(), &task);
        answer_now(&mut root, out, Some((body.as_bytes(), at)));
        let after = frame(&build(&root, &tui), FULL, &mut Focus::default());
        let before: Vec<_> = before.lines().take(usize::from(FULL.rows)).collect();
        let after: Vec<_> = after.lines().take(usize::from(FULL.rows)).collect();
        assert!(before[1].starts_with("Status, 06:58:"));
        assert_eq!(after[1], expected);
        assert_eq!(after[0], before[0]);
        assert_eq!(after[2..], before[2..]);
    }
}
