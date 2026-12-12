//! The launchpad tabs, laid with the measured body rows of the window.
use super::{
    BRIEF_AT, CHAT, FOUR_POINTS, MINUTE, NOW, PROJECT, change_piece, deliver_history, editing_name, f, family,
    history_example, line, me, on, piece, project_needs, read_home, status, team, with_change_part,
};
use crate::{
    Preference, Row, Scheme, Tab, Told, Tui,
    view::{
        self, foot,
        launchpad::{self, Entry, NeedRow},
    },
};
use jig_client::{Down, Readable, Readout, Up, contract as c};
use skein_lib::{List, Queue, Token};
use skein_ui::Role;
use skein_ui_screen::{Focus, Frame, Size, render};
use temper_client_domain::{self as d, Address, Domain, Event, Request, pages::needs::Count};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_client_view_parts::shared::NeedMark;
use temper_client_view_parts::shared::NeedTarget;
use w::Record;

const FULL: Size = Size { columns: 80, rows: 24 };
const WIDE: Size = Size { columns: 110, rows: 32 };
const NARROW: Size = Size { columns: 40, rows: 12 };
const NARROW_KEYS: Size = Size { columns: 40, rows: 14 }; // Enough body rows to show both page-key lines.
// "Rename the billing tables" is the second of the chats numbered from 20.
const BILLING_CHAT: u64 = 21;

fn root(scrolled: bool) -> Domain {
    root_with_status_agent(scrolled, true)
}

fn root_with_status_agent(scrolled: bool, status_agent: bool) -> Domain {
    // In flight's newest-started order, independent of last activity.
    const MILESTONE: u64 = 13;
    const GOAL: u64 = 12;
    const CHANGE: u64 = 11;
    const LAND: u64 = 10;
    const DIRECT: u32 = 3;
    let mut working = line(CHAT + 1, b"csv-export questions", BRIEF_AT, false);
    working.waits_on = c::WaitsOn::Nothing;
    working.chip.details.phase = c::ChipPhase::Active(c::RunStage::Running { attempt: 1 });
    let mut milestone = piece(
        MILESTONE,
        b"milestone",
        b"A lived-in playground with two guided walkthroughs for newcomers",
        BRIEF_AT - 3 * MINUTE,
    );
    milestone.waits_on = c::WaitsOn::Delegates;
    milestone.chip.details.details.live_delegates = DIRECT;
    milestone.delegates_total = DIRECT;
    milestone.ordinary_delegates = c::OrdinaryDelegates { done: 0, running: 0, waiting: DIRECT, total: DIRECT };
    let mut goal = with_change_part(piece(GOAL, b"goal", b"Translate the guide", BRIEF_AT), None, Some(b"translating"));
    goal.waits_on = c::WaitsOn::Nothing;
    goal.chip.details.phase = working.chip.details.phase.clone();
    goal.delegates_total = 4;
    goal.delegates_done = 2;
    goal.chip.details.details.live_delegates = 2;
    goal.ordinary_delegates = c::OrdinaryDelegates { done: 2, running: 2, waiting: 0, total: 4 };
    let mut change = with_change_part(
        change_piece(CHANGE, b"Named project URLs", BRIEF_AT - MINUTE),
        Some(w::ChangeStep::Building),
        Some(b"implementing"),
    );
    change.chip.details.phase = c::ChipPhase::Closing(c::ClosingStage::Effects);
    let mut land = piece(LAND, b"land", b"Group the keys", BRIEF_AT - 2 * MINUTE);
    land.ordinary_delegates = c::OrdinaryDelegates::ZERO;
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
    let [first, second, _, fourth] = FOUR_POINTS;
    // Two lines at 80 columns, leaving room there for all four pieces.
    let point = b"Project URLs now use names, and you can choose how work runs without losing the conversation you already opened.";
    let document = w::ProjectStatus { status_agent, ..status(true, &[first, second, point, fourth]) };
    let (mut root, watches) = read_home(
        Some(&document),
        chats.as_slice(),
        &[milestone, goal, change, land],
        &project_needs(true, false),
        None,
        Address::Home { project: PROJECT },
        me(false),
        Some(team::Fixture { roles: Some(&[b"Prover", b"Triager", b"Writer"]), areas: true, you: true }),
        None,
    );
    deliver_history(&mut root, watches.ended.expect("ended-work read"), &history_example(NOW, 3 * 60 * MINUTE), true);
    root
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
                target: NeedTarget::Object(c::ObjectKey::Task(task)),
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
        let mut part = launchpad::read(root, tui, &words, NOW, &mut launchpad::FirstShown::new());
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
            "launchpad-status-80x24-dark",
            Tab::Status,
            Scheme::Dark,
            FULL,
            include_bytes!("../golden/launchpad-status-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-status-80x24-light",
            Tab::Status,
            Scheme::Light,
            FULL,
            include_bytes!("../golden/launchpad-status-80x24-light.txt").as_slice(),
        ),
        (
            "launchpad-status-110x32-dark",
            Tab::Status,
            Scheme::Dark,
            WIDE,
            include_bytes!("../golden/launchpad-status-110x32-dark.txt").as_slice(),
        ),
        (
            "launchpad-status-110x32-light",
            Tab::Status,
            Scheme::Light,
            WIDE,
            include_bytes!("../golden/launchpad-status-110x32-light.txt").as_slice(),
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
            "launchpad-keys-40x14-dark",
            Tab::Chats,
            Scheme::Dark,
            NARROW_KEYS,
            include_bytes!("../golden/launchpad-keys-40x14-dark.txt").as_slice(),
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
        check_frame(root, &mut tui, scheme, size, empty, name, expected);
    }
    row_name_golden(&mut normal);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden table embeds its reviewed prints")]
fn status_without_the_brief_keeps_both_work_sections() {
    let root = root_with_status_agent(false, false);
    for (name, scheme, expected) in [
        (
            "launchpad-status-agent-off-80x24-dark",
            Scheme::Dark,
            include_bytes!("../golden/launchpad-status-agent-off-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-status-agent-off-80x24-light",
            Scheme::Light,
            include_bytes!("../golden/launchpad-status-agent-off-80x24-light.txt").as_slice(),
        ),
    ] {
        let mut tui = on(Tab::Status);
        tui.step(Told::Size { columns: FULL.columns });
        check_frame(&root, &mut tui, scheme, FULL, false, name, expected);
    }
}

fn check_frame(root: &Domain, tui: &mut Tui, scheme: Scheme, size: Size, empty: bool, name: &str, expected: &[u8]) {
    let view = laid(root, tui, scheme, size, empty);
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

const CONFIG_ME: Token = Token::new(0); // The unlinked fixture allocates its Me watch first.
const STATUS_AGENT_KIND: u32 = 23;

fn config_role(root: &mut Domain, role: c::HeldRole) {
    let mut me = root.pages().me(root.client()).unwrap().clone();
    let project = me.projects.get_mut(0).unwrap();
    project.name = c::DocumentText::complete(c::Text::new(b"fabrig".as_slice().into(), 32).unwrap());
    project.role = role;
    f::deliver(root, CONFIG_ME, me);
}

fn config_root() -> (Domain, Token, Token) {
    let mut root = root(false);
    config_role(&mut root, c::HeldRole::Owner);
    let subject = d::forge::dial::watch(&f::limits().forge).unwrap();
    let out = f::event(&mut root, Event::Config);
    let mut dial = None;
    let mut status_agent = None;
    for request in &out {
        if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request {
            if let Down::Open { watch, subject: opened, .. } = down
                && *opened == subject
            {
                dial = Some(*watch);
            }
            if let Down::Read { read, what: Readable::Family { scope: c::Scope::Project(PROJECT), record, .. } } = down
                && record.family == wire::FORGE
                && wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
                    == w::Read::Setting(w::SettingRead { kind: STATUS_AGENT_KIND, scope: PROJECT, number: 1 })
            {
                status_agent = Some(*read);
            }
        }
    }
    (root, dial.expect("the Config dial watch"), status_agent.expect("the Config setting read"))
}

fn deliver_status_agent(root: &mut Domain, read: Token, on: bool) {
    let answer = w::SettingAnswer {
        revision: Some(1),
        value: Some(w::StatusAgent { on }.encode(&w::CEILINGS).unwrap()),
        files: List::with_capacity(0),
        areas_from: None,
        combine_from: None,
        stock: None,
        inactive: List::with_capacity(0),
    };
    let result = Readout::Family { family: wire::FORGE, record: Some(wire::setting_answer(&answer)) };
    f::client(root, jig_client::Event::Up { up: Up::ReadDone { read, result } });
}

fn deliver_default_dial(root: &mut Domain, watch: Token) {
    let record = family(wire::dials(&w::Dials { rows: List::with_capacity(0) }));
    f::client(root, jig_client::Event::Up { up: Up::FamilyDelivered { watch, record, digest: [0; 32] } });
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden table embeds its reviewed prints")]
fn config_draws_the_preference_rows() {
    const SHORT: Size = Size { columns: 64, rows: 24 };
    const EXAMPLE: Size = Size { columns: 100, rows: 24 };
    let (mut root, watch, _) = config_root();
    deliver_default_dial(&mut root, watch);
    for (name, scheme, size, shown, expected) in [
        (
            "launchpad-config-80x24-dark",
            Scheme::Dark,
            FULL,
            false,
            include_bytes!("../golden/launchpad-config-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-config-80x24-light",
            Scheme::Light,
            FULL,
            false,
            include_bytes!("../golden/launchpad-config-80x24-light.txt").as_slice(),
        ),
        (
            "launchpad-config-100x24-dark",
            Scheme::Dark,
            EXAMPLE,
            false,
            include_bytes!("../golden/launchpad-config-100x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-config-100x24-light",
            Scheme::Light,
            EXAMPLE,
            false,
            include_bytes!("../golden/launchpad-config-100x24-light.txt").as_slice(),
        ),
        (
            "launchpad-config-110x32-dark",
            Scheme::Dark,
            WIDE,
            false,
            include_bytes!("../golden/launchpad-config-110x32-dark.txt").as_slice(),
        ),
        (
            "launchpad-config-110x32-light",
            Scheme::Light,
            WIDE,
            false,
            include_bytes!("../golden/launchpad-config-110x32-light.txt").as_slice(),
        ),
        (
            "launchpad-config-shown-64x24-dark",
            Scheme::Dark,
            SHORT,
            true,
            include_bytes!("../golden/launchpad-config-shown-64x24-dark.txt").as_slice(),
        ),
    ] {
        let mut tui = on(Tab::Config);
        tui.step(Told::Size { columns: size.columns });
        tui.step(Told::Thinking { shown });
        tui.step(Told::Picked { row: Some(Row::Preference { preference: Preference::Thinking }), in_list: true });
        let view = laid(&root, &mut tui, scheme, size, false);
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
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test finds each Config row by its name")]
fn config_draws_only_local_preferences_without_a_dial_document() {
    for end in [None, Some(c::WatchEnd::NotAllowed), Some(c::WatchEnd::SubjectEnded)] {
        let (mut root, watch, _) = config_root();
        if let Some(end) = end {
            deliver_default_dial(&mut root, watch);
            f::client(&mut root, jig_client::Event::Up { up: Up::WatchEnded { watch, end } });
        }
        let mut tui = on(Tab::Config);
        tui.step(Told::Size { columns: FULL.columns });
        let view = laid(&root, &mut tui, Scheme::Dark, FULL, false);
        let tree = view.tree();
        for (name, shown) in
            [(b"Thinking".as_slice(), true), (b"Theme", true), (b"Your dial", false), (b"Status agent", false)]
        {
            assert_eq!(tree.nodes().iter().any(|node| f::text(tree, node).as_ref() == name), shown);
        }
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test locates the dial value by its text")]
fn config_dims_the_asked_position_while_a_write_is_out() {
    let (mut root, watch, _) = config_root();
    deliver_default_dial(&mut root, watch);
    f::event(
        &mut root,
        Event::Act {
            action: d::Action::Pages(d::pages::Act::SetDial { project: PROJECT, position: w::ReachDial::HandsOff }),
        },
    );
    let mut tui = on(Tab::Config);
    tui.step(Told::Size { columns: FULL.columns });
    tui.step(Told::Picked { row: Some(Row::Preference { preference: Preference::Dial }), in_list: true });
    let view = laid(&root, &mut tui, Scheme::Dark, FULL, false);
    let tree = view.tree();
    let value = tree.nodes().iter().find(|node| f::text(tree, node).as_ref() == b"hands-off").expect("dial value");
    assert_eq!(value.styles.as_slice(), [crate::look::HINT]);
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden table embeds its reviewed prints")]
fn config_status_agent_off_and_on_are_their_goldens() {
    for (name, scheme, enabled, expected) in [
        (
            "launchpad-config-status-agent-off-80x24-dark",
            Scheme::Dark,
            false,
            include_bytes!("../golden/launchpad-config-status-agent-off-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-config-status-agent-off-80x24-light",
            Scheme::Light,
            false,
            include_bytes!("../golden/launchpad-config-status-agent-off-80x24-light.txt").as_slice(),
        ),
        (
            "launchpad-config-status-agent-on-80x24-dark",
            Scheme::Dark,
            true,
            include_bytes!("../golden/launchpad-config-status-agent-on-80x24-dark.txt").as_slice(),
        ),
        (
            "launchpad-config-status-agent-on-80x24-light",
            Scheme::Light,
            true,
            include_bytes!("../golden/launchpad-config-status-agent-on-80x24-light.txt").as_slice(),
        ),
    ] {
        let (mut root, dial, read) = config_root();
        deliver_default_dial(&mut root, dial);
        deliver_status_agent(&mut root, read, enabled);
        let mut tui = on(Tab::Config);
        tui.step(Told::Size { columns: FULL.columns });
        tui.step(Told::Picked { row: Some(Row::Preference { preference: Preference::StatusAgent }), in_list: true });
        let view = laid(&root, &mut tui, scheme, FULL, false);
        super::super::goldens::check(&[super::super::goldens::Golden {
            name,
            tree: view.tree(),
            scheme,
            size: FULL,
            background: Some(crate::theme::palette(scheme)[0].1),
            focus: Focus::default(),
            want: expected,
        }]);
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test finds each Config row by its name")]
fn config_hides_the_switch_when_the_project_owner_becomes_member() {
    let (mut root, dial, read) = config_root();
    deliver_default_dial(&mut root, dial);
    deliver_status_agent(&mut root, read, true);
    config_role(&mut root, c::HeldRole::Member);
    let mut tui = on(Tab::Config);
    tui.step(Told::Size { columns: FULL.columns });
    let view = laid(&root, &mut tui, Scheme::Dark, FULL, false);
    let tree = view.tree();
    for (name, shown) in
        [(b"Thinking".as_slice(), true), (b"Theme", true), (b"Your dial", true), (b"Status agent", false)]
    {
        assert_eq!(tree.nodes().iter().any(|node| f::text(tree, node).as_ref() == name), shown);
    }
}

#[test]
#[expect(clippy::disallowed_methods, reason = "the test locates the switch value by its text")]
fn config_dims_the_asked_switch_value_until_it_answers() {
    let (mut root, _, read) = config_root();
    deliver_status_agent(&mut root, read, false);
    f::event(
        &mut root,
        Event::Act { action: d::Action::Pages(d::pages::Act::SetStatusAgent { project: PROJECT, on: true }) },
    );
    let mut tui = on(Tab::Config);
    tui.step(Told::Size { columns: FULL.columns });
    tui.step(Told::Picked { row: Some(Row::Preference { preference: Preference::StatusAgent }), in_list: true });
    let view = laid(&root, &mut tui, Scheme::Dark, FULL, false);
    let tree = view.tree();
    let value = tree.nodes().iter().find(|node| f::text(tree, node).as_ref() == b"on").expect("asked value");
    assert_eq!(value.styles.as_slice(), [crate::look::HINT]);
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
#[expect(clippy::disallowed_macros, reason = "the golden embeds its reviewed print")]
fn stock_and_follow_needs_on_the_launchpad_are_their_golden() {
    use skein_lib::Wall;
    use temper_client_view_kit::needs::{approval_needs, follow_need, stock_need};
    let mut person = me(false);
    person.projects.get_mut(0).unwrap().name = f::me(&[b"acme"]).projects.get(0).unwrap().name.clone();
    let (mut root, _) = read_home(
        Some(&status(false, &[])),
        &[],
        &[],
        &List::with_capacity(0),
        None,
        Address::Home { project: PROJECT },
        person,
        None,
        None,
    );
    let follow = d::forge::approvals::FollowNeed {
        project: PROJECT,
        since: Wall::from_nanos(NOW.as_nanos() - 2 * MINUTE),
        bound: super::NEED_DUE,
        ..follow_need()
    };
    approval_needs(&mut root, &[], 0, &[follow], &[stock_need(PROJECT, NOW)]);
    let mut tui = on(Tab::Needs);
    tui.step(Told::Size { columns: FULL.columns });
    let scheme = Scheme::Dark;
    let view = laid(&root, &mut tui, scheme, FULL, true);
    super::super::goldens::check(&[super::super::goldens::Golden {
        name: "launchpad-stock-80x24-dark",
        tree: view.tree(),
        scheme,
        size: FULL,
        background: Some(crate::theme::palette(scheme)[0].1),
        focus: Focus::default(),
        want: include_bytes!("../golden/launchpad-stock-80x24-dark.txt"),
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
    assert_eq!(launchpad::read(&root, &tui, &words, NOW, &mut launchpad::FirstShown::new()).rows().len(), 12);
    for measured in [false, true] {
        let mut part = launchpad::read(&root, &tui, &words, NOW, &mut launchpad::FirstShown::new());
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

#[test]
#[expect(clippy::disallowed_methods, reason = "the test finds the confinement row by its name")]
fn config_shows_confinement_for_deployment_owners() {
    use d::pages::run_confinement::{self, Choice};

    for (role, enabled) in [(None, false), (Some(c::HeldRole::Owner), false), (Some(c::HeldRole::Owner), true)] {
        let mut root = root(false);
        config_role(&mut root, c::HeldRole::Owner);
        let mut me = root.pages().me(root.client()).unwrap().clone();
        me.deployment_role = role;
        f::deliver(&mut root, CONFIG_ME, me);
        let out = f::event(&mut root, Event::Config);
        let mut read = None;
        for request in &out {
            if let Request::Unlinked { request: jig_client::UnlinkedRequest::Down { down } } = request
                && let Down::Read { read: here, what: Readable::Family { scope: c::Scope::Deployment, record, .. } } =
                    down
                && record.family == wire::FORGE
                && wire::decode_reading(&record.bytes, &w::CEILINGS).unwrap().read
                    == w::Read::Setting(w::SettingRead { kind: 24, scope: 0, number: 1 })
            {
                read = Some(*here);
            }
        }
        assert_eq!(read.is_some(), role.is_some());
        if let Some(read) = read {
            let value = if enabled {
                let projects = List::from_boxed(Box::new([PROJECT]));
                Some(w::RunConfinement { projects }.encode(&w::CEILINGS).unwrap())
            } else {
                None
            };
            let answer = w::SettingAnswer {
                revision: Some(1),
                value,
                files: List::with_capacity(0),
                areas_from: None,
                combine_from: None,
                stock: None,
                inactive: List::with_capacity(0),
            };
            let result = Readout::Family { family: wire::FORGE, record: Some(wire::setting_answer(&answer)) };
            f::client(&mut root, jig_client::Event::Up { up: Up::ReadDone { read, result } });
        }
        assert_eq!(run_confinement::choice(&root, PROJECT), role.map(|_| Choice { on: enabled, sending: false }));
        let mut tui = on(Tab::Config);
        tui.step(Told::Size { columns: FULL.columns });
        let view = laid(&root, &mut tui, Scheme::Dark, FULL, false);
        let tree = view.tree();
        assert_eq!(tree.nodes().iter().any(|node| f::text(tree, node).as_ref() == b"Run confinement"), role.is_some());
    }
}
