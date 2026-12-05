//! The four launchpad tabs, laid with the measured body rows of the window.
use super::{
    BRIEF_AT, CHAT, FOUR_POINTS, MINUTE, NOW, PARTY, PROJECT, editing_name, f, goal, home_team, line, on,
    project_needs, team,
};
use crate::{
    Row, Scheme, Tab, Told, Tui,
    view::{
        self, foot,
        launchpad::{self, Entry, NeedRow},
    },
};
use jig_client::contract as c;
use skein_lib::{List, Queue};
use skein_ui::Role;
use skein_ui_screen::{Focus, Frame, Size, render};
use temper_client_domain::{Address, Domain, pages::needs::Count};
use temper_client_view_parts::shared::NeedMark;

const FULL: Size = Size { columns: 80, rows: 24 };
const WIDE: Size = Size { columns: 110, rows: 32 };
const NARROW: Size = Size { columns: 40, rows: 12 };
// "Rename the billing tables" is the second of the chats numbered from 20.
const BILLING_CHAT: u64 = 21;

fn root(scrolled: bool) -> Domain {
    let mut working = line(CHAT + 1, b"csv-export questions", BRIEF_AT, false);
    working.waits_on = c::WaitsOn::Nothing;
    working.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: 1 });
    let mut active_goal = goal(7, BRIEF_AT, PARTY, false);
    active_goal.waits_on = c::WaitsOn::Nothing;
    active_goal.chip.details.phase = working.chip.details.phase.clone();
    active_goal.delegates_total = 3;
    active_goal.delegates_done = 2;
    let mut paused = goal(8, BRIEF_AT - MINUTE, PARTY, false);
    paused.delegates_total = 0;
    paused.chip.title = c::DocumentText::complete(c::Text::new(b"Porter's budget".as_slice().into(), 64).unwrap());
    let mut chats = List::with_capacity(32);
    chats.push(line(CHAT, b"Away mode", 492 * MINUTE, false)).unwrap();
    chats.push(working).unwrap();
    for (index, title) in [
        "Why does kache miss on CI?",
        "Rename the billing tables",
        "Ask temper",
        "Draft: monthly totals page",
        "Porter's budget",
        "Spike: SQLite for the queue",
        "Review workspace cleanup",
        "Archive old meetings",
        "Add a heading to the report",
        "Write release notes",
    ]
    .into_iter()
    .enumerate()
    {
        let task = 20_u64.checked_add(u64::try_from(index).unwrap()).unwrap();
        let at = BRIEF_AT.saturating_sub(task.saturating_mul(MINUTE));
        let mut row = line(task, title.as_bytes(), at, false);
        row.waits_on = c::WaitsOn::Nothing;
        chats.push(row).unwrap();
    }
    if scrolled {
        chats.push(line(30, b"Read the manual", BRIEF_AT - 30 * MINUTE, false)).unwrap();
        chats.push(line(31, b"Discuss worktree setup", BRIEF_AT - 31 * MINUTE, false)).unwrap();
        for task in 40_u64..56 {
            let at = BRIEF_AT.saturating_sub(task.saturating_mul(MINUTE));
            let title: &[u8] = if task == 55 { b"Previous report" } else { b"Archived report" };
            chats.push(line(task, title, at, true)).unwrap();
        }
    }
    home_team(
        Some(true),
        chats.as_slice(),
        &[active_goal, paused],
        &project_needs(true, false),
        None,
        Address::Home { project: PROJECT },
        &FOUR_POINTS,
        false,
        Some(team::Fixture { roles: Some(&[b"Prover", b"Triager", b"Writer"]), areas: true, you: true }),
    )
}

fn review_needs(part: &mut launchpad::Launchpad) {
    part.needs_count = Count { count: 4, cut: true };
    part.overdue = true;
    if part.tab != Some(Tab::Needs) {
        return;
    }
    part.entries.clear();
    for (task, mark, title, overdue) in [
        (20, NeedMark::Question, "csv-export: comma or semicolon?", false),
        (21, NeedMark::Money, "Porter: raise its weekly budget?", false),
        (22, NeedMark::SignOff, "Monthly totals: ready for review", true),
        (23, NeedMark::Other, "Proposal: review the new way", false),
    ] {
        part.entries
            .push(Entry::Need(NeedRow {
                object: c::ObjectKey::Task(task),
                mark,
                words: title.as_bytes().into(),
                asked: b"asked 20 min ago".as_slice().into(),
                overdue,
            }))
            .unwrap();
    }
}

fn laid(root: &Domain, tui: &mut Tui, scheme: Scheme, size: Size, empty: bool) -> crate::View {
    let words = f::words();
    let mut view = f::view();
    let theme = crate::theme(scheme, Some(crate::theme::palette(scheme)[0].1));
    let mut frame = Frame::new(size);
    for measured in [false, true] {
        let mut part = launchpad::read(root, tui, &words, NOW);
        let mut foot = foot::read(root, tui, &words, NOW);
        if !empty {
            review_needs(&mut part);
            part.seat(tui.window_first(), usize::from(tui.body_rows()), &words);
            foot.needs = Count { count: 4, cut: true };
            foot.closed = Some("Claude Opus 5.5 · high".as_bytes().into());
        }
        view::signed(
            &mut view,
            &view::Signed { body: view::Body::Launchpad(part), foot },
            root,
            &mut Queue::uncapped(),
        );
        let mut focus = Focus::default();
        render(view.tree(), &theme, size, &mut focus, &mut frame);
        if measured {
            assert_eq!(tui.body_rows(), focus.rows);
        } else {
            tui.step(Told::Body { rows: focus.rows });
        }
    }
    view
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden table embeds its reviewed prints")]
#[expect(clippy::too_many_lines, reason = "one reviewed table holds the tab, size, scheme and print together")]
fn the_launchpads_are_their_goldens() {
    let mut normal = root(false);
    let scrolled = root(true);
    let (none, _) = f::live(Some(f::me(&[])));
    for (name, tab, scheme, size, expected) in [
        (
            "launchpad-80x24-dark",
            Tab::Chats,
            Scheme::Dark,
            FULL,
            include_bytes!("../golden/launchpad-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-80x24-light",
            Tab::Chats,
            Scheme::Light,
            FULL,
            include_bytes!("../golden/launchpad-80x24-light.txt").as_slice(),
        ),
        (
            "launchpad-110x32-dark",
            Tab::Chats,
            Scheme::Dark,
            WIDE,
            include_bytes!("../golden/launchpad-110x32-dark.txt").as_slice(),
        ),
        (
            "launchpad-110x32-light",
            Tab::Chats,
            Scheme::Light,
            WIDE,
            include_bytes!("../golden/launchpad-110x32-light.txt").as_slice(),
        ),
        (
            "launchpad-needs-80x24-dark",
            Tab::Needs,
            Scheme::Dark,
            FULL,
            include_bytes!("../golden/launchpad-needs-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-needs-80x24-light",
            Tab::Needs,
            Scheme::Light,
            FULL,
            include_bytes!("../golden/launchpad-needs-80x24-light.txt").as_slice(),
        ),
        (
            "launchpad-needs-110x32-dark",
            Tab::Needs,
            Scheme::Dark,
            WIDE,
            include_bytes!("../golden/launchpad-needs-110x32-dark.txt").as_slice(),
        ),
        (
            "launchpad-needs-110x32-light",
            Tab::Needs,
            Scheme::Light,
            WIDE,
            include_bytes!("../golden/launchpad-needs-110x32-light.txt").as_slice(),
        ),
        (
            "launchpad-team-80x24-dark",
            Tab::Team,
            Scheme::Dark,
            FULL,
            include_bytes!("../golden/launchpad-team-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-team-80x24-light",
            Tab::Team,
            Scheme::Light,
            FULL,
            include_bytes!("../golden/launchpad-team-80x24-light.txt").as_slice(),
        ),
        (
            "launchpad-team-110x32-dark",
            Tab::Team,
            Scheme::Dark,
            WIDE,
            include_bytes!("../golden/launchpad-team-110x32-dark.txt").as_slice(),
        ),
        (
            "launchpad-team-110x32-light",
            Tab::Team,
            Scheme::Light,
            WIDE,
            include_bytes!("../golden/launchpad-team-110x32-light.txt").as_slice(),
        ),
        (
            "launchpad-brief-80x24-dark",
            Tab::Brief,
            Scheme::Dark,
            FULL,
            include_bytes!("../golden/launchpad-brief-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-brief-80x24-light",
            Tab::Brief,
            Scheme::Light,
            FULL,
            include_bytes!("../golden/launchpad-brief-80x24-light.txt").as_slice(),
        ),
        (
            "launchpad-brief-110x32-dark",
            Tab::Brief,
            Scheme::Dark,
            WIDE,
            include_bytes!("../golden/launchpad-brief-110x32-dark.txt").as_slice(),
        ),
        (
            "launchpad-brief-110x32-light",
            Tab::Brief,
            Scheme::Light,
            WIDE,
            include_bytes!("../golden/launchpad-brief-110x32-light.txt").as_slice(),
        ),
        (
            "launchpad-chats-closed-80x24-dark",
            Tab::Chats,
            Scheme::Dark,
            FULL,
            include_bytes!("../golden/launchpad-chats-closed-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-40x12-dark",
            Tab::Chats,
            Scheme::Dark,
            NARROW,
            include_bytes!("../golden/launchpad-40x12-dark.txt").as_slice(),
        ),
        (
            "launchpad-keys-80x24-dark",
            Tab::Chats,
            Scheme::Dark,
            FULL,
            include_bytes!("../golden/launchpad-keys-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-keys-80x24-light",
            Tab::Chats,
            Scheme::Light,
            FULL,
            include_bytes!("../golden/launchpad-keys-80x24-light.txt").as_slice(),
        ),
        (
            "launchpad-keys-40x12-dark",
            Tab::Chats,
            Scheme::Dark,
            NARROW,
            include_bytes!("../golden/launchpad-keys-40x12-dark.txt").as_slice(),
        ),
        (
            "launchpad-none-80x24-dark",
            Tab::Chats,
            Scheme::Dark,
            FULL,
            include_bytes!("../golden/launchpad-none-80x24-dark.txt").as_slice(),
        ),
    ] {
        let scroll = name.starts_with("launchpad-chats-closed");
        let empty = name.starts_with("launchpad-none");
        let root = if scroll {
            &scrolled
        } else if empty {
            &none
        } else {
            &normal
        };
        let mut tui = on(tab);
        tui.step(Told::Size { columns: size.columns });
        if name.starts_with("launchpad-keys") {
            tui.step(Told::Keys { shown: true });
        }
        if scroll {
            tui.step(Told::ClosedChats { shown: true });
            tui.step(Told::Picked { row: Some(Row::Chat { task: 46 }), in_list: true });
            tui.step(Told::Window { first: 10 });
        }
        let view = laid(root, &mut tui, scheme, size, empty);
        super::super::goldens::check(&[super::super::goldens::Golden {
            name,
            tree: view.tree(),
            scheme,
            size,
            background: Some(crate::theme::palette(scheme)[0].1),
            focus: Focus::default(),
            want: expected,
        }]);
    }
    row_name_golden(&mut normal);
}

#[expect(clippy::disallowed_macros, reason = "the golden embeds its reviewed print")]
fn row_name_golden(root: &mut Domain) {
    let mut tui = on(Tab::Chats);
    tui.step(Told::Size { columns: FULL.columns });
    editing_name(root, &mut tui, BILLING_CHAT, b"");
    let scheme = Scheme::Dark;
    let view = laid(root, &mut tui, scheme, FULL, false);
    super::super::goldens::check(&[super::super::goldens::Golden {
        name: "launchpad-rename-80x24-dark",
        tree: view.tree(),
        scheme,
        size: FULL,
        background: Some(crate::theme::palette(scheme)[0].1),
        focus: Focus::default(),
        want: include_bytes!("../golden/launchpad-rename-80x24-dark.txt"),
    }]);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden embeds its reviewed print")]
fn the_bare_word_launchpad_is_its_golden() {
    let mut root = root(false);
    super::chat_words(&mut root, b"t");
    let mut tui = on(Tab::Chats);
    tui.step(Told::Size { columns: FULL.columns });
    let scheme = Scheme::Dark;
    let view = laid(&root, &mut tui, scheme, FULL, false);
    super::super::goldens::check(&[super::super::goldens::Golden {
        name: "launchpad-word-80x24-dark",
        tree: view.tree(),
        scheme,
        size: FULL,
        background: Some(crate::theme::palette(scheme)[0].1),
        focus: Focus::default(),
        want: include_bytes!("../golden/launchpad-word-80x24-dark.txt"),
    }]);
}

#[test]
fn a_note_that_wraps_takes_two_rows_from_the_window() {
    // 24 rows less the four-row header, two tab rows, four footer rows,
    // Open, the lower hint and a blank followed by the two-row note.
    const VISIBLE_CHATS: usize = 9;
    let root = root(false);
    let mut tui = on(Tab::Chats);
    tui.step(Told::Size { columns: FULL.columns });
    let words = f::words();
    let theme = crate::theme(Scheme::Dark, None);
    let mut view = f::view();
    let mut frame = Frame::new(FULL);
    assert_eq!(launchpad::read(&root, &tui, &words, NOW).rows().len(), 12);
    for measured in [false, true] {
        let mut part = launchpad::read(&root, &tui, &words, NOW);
        part.notes.lines = Box::new([
            b"A note follows the chat list and is long enough to wrap to another row in the body at eighty columns."
                .as_slice()
                .into(),
        ]);
        part.seat(0, usize::from(tui.body_rows()), &words);
        let foot = foot::read(&root, &tui, &words, NOW);
        view::signed(
            &mut view,
            &view::Signed { body: view::Body::Launchpad(part), foot },
            &root,
            &mut Queue::uncapped(),
        );
        let mut focus = Focus::default();
        render(view.tree(), &theme, FULL, &mut focus, &mut frame);
        if !measured {
            tui.step(Told::Body { rows: focus.rows });
        }
    }
    assert_eq!(f::count(view.tree(), Role::Item), VISIBLE_CHATS);
    f::find(view.tree(), Role::Paragraph, "  ↓ 3 more  ·  c shows closed".as_bytes());
}
