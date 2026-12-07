//! Single keys in the launchpad list (temper/docs/design/client/tui/pages/keys.md, 1–3 and 5).
use super::*;
use temper_client_tui::Notice;
use temper_client_view::shared::NeedTarget;

const DRAFT: &[u8] = b"fix the flaky";
const FIRST: Row = Row::Chat { task: NEWEST };
const LAST: Row = Row::Chat { task: OLDER };
const PICK_FIRST: Event = Event::Picked { row: Some(FIRST) };

fn press(host: &mut Host, key: Key) -> Duties {
    host.frame();
    host.report(Report::Key(key))
}

#[test]
fn box_keys_pick_the_ends_of_the_list_without_taking_words() {
    let mut host = left_off_host();
    typed(&mut host, DRAFT);
    for (key, row) in [
        (Key::Escape, FIRST),
        (Key::Control(b'g'), FIRST),
        (Key::Down, FIRST),
        (Key::Control(b'n'), FIRST),
        (Key::Up, LAST),
        (Key::Control(b'p'), LAST),
    ] {
        empty(&press(&mut host, Key::Home));
        assert_eq!(host.event_of(&key), Some(Event::Picked { row: Some(row) }), "{key:?}");
        empty(&press(&mut host, key));
        assert_eq!(host.view.picked(), Some((row, true)));
        assert_eq!(host.words(), DRAFT);
        let field = host.tree().find(host.view.box_node().expect("box")).expect("field");
        assert!(field.styles.as_slice().contains(&temper_client_tui::look::HINT));
        assert!(host.frame().cursor().is_none());
        empty(&press(&mut host, Key::Escape));
        assert_eq!(host.view.picked(), None);
        assert!(host.frame().cursor().is_some());
        assert_eq!(usize::try_from(host.focus.caret).unwrap(), DRAFT.len());
    }
}

#[test]
fn left_enters_the_list_only_from_an_empty_box_with_rows() {
    let mut host = left_off_host();
    assert_eq!(host.event_of(&Key::Left), Some(PICK_FIRST));
    empty(&press(&mut host, Key::Left));
    assert_eq!(host.view.picked(), Some((FIRST, true)));
    empty(&press(&mut host, Key::Escape));
    typed(&mut host, DRAFT);
    empty(&press(&mut host, Key::End));
    let caret = host.focus.caret;
    empty(&press(&mut host, Key::Left));
    assert_eq!(host.focus.caret, caret - 1);
    assert_eq!(host.view.picked(), None);
    empty(&press(&mut host, Key::Home));
    empty(&press(&mut host, Key::Left));
    assert_eq!(host.view.picked(), None);

    let mut empty_tab = launchpad_with_rows(&back::empty_tasks());
    for key in [Key::Left, Key::Escape, Key::Control(b'g'), Key::Up, Key::Down, Key::Control(b'p'), Key::Control(b'n')]
    {
        assert_eq!(empty_tab.event_of(&key), None);
        empty(&press(&mut empty_tab, key));
        assert_eq!(empty_tab.view.picked(), None);
        assert!(empty_tab.frame().cursor().is_some());
    }
}

#[test]
fn escape_returns_to_the_row_kept_by_slash_words_without_a_menu() {
    const WORDS: &[u8] = b"/unfinished words";
    let mut host = left_off_host();
    empty(&press(&mut host, Key::Up));
    typed(&mut host, WORDS);
    assert_eq!(host.view.picked(), Some((LAST, false)));
    assert_eq!(host.event_of(&Key::Escape), Some(Event::Picked { row: Some(LAST) }));
    empty(&press(&mut host, Key::Escape));
    assert_eq!(host.view.picked(), Some((LAST, true)));
    assert_eq!(host.words(), WORDS);
    assert!(host.frame().cursor().is_none());
}

fn home_with_role() -> (Host, u64) {
    let (mut host, watches, _) = back::home_except(None);
    let roles = watches.watch(root::pages::launchpad::Part::Team);
    let arrived = delivery(&mut host, roles, &w::DeliveryValue::Tasks(talk::role_tasks()));
    admit(&mut host, arrived);
    finish_launchpad_wait(&mut host);
    (host, roles)
}

#[test]
fn numbered_tabs_take_the_first_row_only_when_switching() {
    let (mut host, _) = home_with_role();
    typed(&mut host, DRAFT);
    empty(&press(&mut host, Key::Up));
    empty(&press(&mut host, Key::Char('1')));
    assert_eq!(host.view.picked(), Some((LAST, true)));
    empty(&press(&mut host, Key::Char('3')));
    assert_eq!(host.view.tab(), Some(Tab::Team));
    assert!(matches!(host.view.picked(), Some((Row::Role { .. }, true))));
    empty(&press(&mut host, Key::Escape));
    assert!(host.frame().cursor().is_some());
    for ch in ['1', '2', '3', '4', '5', 'n', 'q', 'c', '?'] {
        empty(&press(&mut host, Key::Char(ch)));
    }
    assert_eq!(host.view.tab(), Some(Tab::Team));
    assert_eq!(host.words(), b"fix the flaky12345nqc?");

    let mut host = milestone_host();
    let goal = Row::Goal { task: NEWEST };
    close::pick_row(&mut host, goal);
    let thinking = Row::Preference { preference: temper_client_tui::Preference::Thinking };
    for (key, tab, row) in [
        (Key::Tab, Tab::Config, Some(thinking)),
        (Key::Tab, Tab::Chats, Some(FIRST)),
        (Key::BackTab, Tab::Config, Some(thinking)),
        (Key::BackTab, Tab::Status, Some(goal)),
        (Key::Char('1'), Tab::Chats, Some(FIRST)),
        (Key::Char('4'), Tab::Config, Some(thinking)),
        (Key::Char('3'), Tab::Status, Some(goal)),
        (Key::Char('2'), Tab::Needs, None),
    ] {
        press(&mut host, key);
        assert_eq!(host.view.tab(), Some(tab));
        assert_eq!(host.view.picked(), row.map(|row| (row, true)));
    }
}

#[test]
fn the_fifth_digit_is_inert_without_team() {
    let mut host = left_off_host();
    typed(&mut host, DRAFT);
    for pick in [None, Some(FIRST)] {
        if let Some(row) = pick {
            close::pick_row(&mut host, row);
        }
        empty(&press(&mut host, Key::Char('5')));
        assert_eq!(host.view.tab(), Some(Tab::Chats));
        assert_eq!(host.view.picked(), pick.map(|row| (row, true)));
        assert_eq!(host.words(), DRAFT);
    }
}

#[test]
fn status_stays_open_if_a_role_comes_back() {
    let (mut host, roles) = home_with_role();
    close::pick_row(&mut host, FIRST);
    press(&mut host, Key::Char('3'));
    let ended = delivery(&mut host, roles, &w::DeliveryValue::Tasks(back::empty_tasks()));
    admit(&mut host, ended);
    let arrived = delivery(&mut host, roles, &w::DeliveryValue::Tasks(talk::role_tasks()));
    admit(&mut host, arrived);
    assert_eq!(host.view.tab(), Some(Tab::Status));
}

#[test]
fn list_shortcuts_and_unbound_keys_do_not_type() {
    for draft in [b"".as_slice(), DRAFT] {
        let mut host = close::launchpad_close_host(0);
        typed(&mut host, draft);
        close::pick_row(&mut host, FIRST);
        for (key, notice) in [
            (Key::Char('r'), false),
            (Key::Char('d'), false),
            (Key::Char('o'), false),
            (Key::Char('c'), false),
            (Key::Char('q'), true),
            (Key::Char('x'), true),
            (Key::Char('6'), true),
            (Key::Char(' '), true),
            (Key::Left, false),
            (Key::Control(b'g'), false),
            (Key::Control(b'w'), false),
            (Key::Control(b'k'), false),
            (Key::Control(b'u'), false),
            (Key::Control(b'd'), false),
            (Key::Control(b'y'), false),
            (Key::AltBackspace, false),
            (Key::Alt('d'), false),
            (Key::Delete, false),
            (Key::Backspace, false),
        ] {
            assert_eq!(host.view.picked(), Some((FIRST, true)), "before {key:?}");
            host.tell(Told::Notice { notice: None });
            let duties = press(&mut host, key.clone());
            assert!(!duties.close, "{key:?}");
            assert_eq!(host.words(), draft, "{key:?}");
            assert_eq!(host.state().notice(), notice.then_some(&Notice::Keys), "{key:?}");
            if host.root.pages().chat_name().is_some() || host.root.pages().confirmation().is_some() {
                empty(&press(&mut host, Key::Escape));
            }
        }
        assert_eq!(host.event_of(&Key::Char('n')), Some(Event::Picked { row: None }));
        empty(&press(&mut host, Key::Char('n')));
        assert_eq!(host.words(), draft);
        assert_eq!(host.view.picked(), None);
        assert!(host.frame().cursor().is_some());
        close::pick_row(&mut host, FIRST);
        assert!(press(&mut host, Key::Control(b'c')).close);
    }
}

#[test]
fn an_unbound_character_notices_for_six_seconds() {
    let mut host = close::launchpad_close_host(0);
    host.report(Report::Resize(Size { columns: 120, rows: 24 }));
    close::pick_row(&mut host, FIRST);
    empty(&press(&mut host, Key::Char('q')));
    assert!(text(&mut host).contains("? for keys"));
    let now = host.env.now;
    let wall = host.env.wall;
    host.clocks(now.saturating_add(Duration::from_nanos(5_999_999_999)), wall);
    host.report(Report::Due);
    assert!(text(&mut host).contains("? for keys"));
    host.clocks(now.saturating_add(Duration::from_secs(6)), wall);
    host.report(Report::Due);
    let drawn = text(&mut host);
    assert!(!drawn.contains("? for keys"));
    assert!(drawn.contains("Enter opens · r rename · d close · ? keys"), "{drawn}");
    assert_eq!(host.view.picked(), Some((FIRST, true)));
}

#[test]
fn closing_keys_restores_the_picked_row_and_window() {
    const SIZE: Size = Size { columns: 80, rows: 24 };
    for close in [Key::Char('?'), Key::Escape] {
        let mut host = left_off_host();
        host.report(Report::Resize(SIZE));
        empty(&press(&mut host, Key::Up));
        host.tell(Told::Window { first: 1 });
        host.draw();
        let before = text(&mut host);
        assert_eq!(host.event_of(&Key::Char('?')), Some(Event::Keys { shown: true }));
        empty(&press(&mut host, Key::Char('?')));
        assert!(host.view.keys_shown());
        assert!(host.frame().cursor().is_none());
        assert_eq!(host.event_of(&close), Some(Event::Keys { shown: false }));
        empty(&press(&mut host, close));
        assert_eq!(host.view.picked(), Some((LAST, true)));
        assert_eq!(host.view.window_first(), Some(1));
        assert_eq!(text(&mut host), before);
    }
}

#[test]
fn keys_open_without_taking_the_empty_boxs_focus() {
    let mut host = left_off_host();
    empty(&press(&mut host, Key::Char('?')));
    assert!(host.view.keys_shown());
    assert!(host.frame().cursor().is_some());
    empty(&press(&mut host, Key::Escape));
    assert!(!host.view.keys_shown());
    assert!(host.frame().cursor().is_some());
    assert_eq!(host.view.picked(), None);
}

#[test]
fn escape_folds_the_copy_pane_from_half() {
    use root::pages::chat::document::Mode;
    let (mut host, _, _, _) = super::copy::split_copy_host();
    host.frame();
    assert_eq!(host.event_of(&Key::Escape), Some(Event::Act { act: Act::Mode { mode: Mode::Chat } }));
    drop(press(&mut host, Key::Escape));
    assert_eq!(host.view.pane_mode(), Some(Mode::Chat));
}

#[test]
fn question_mark_types_when_the_keys_cannot_open() {
    let mut launchpad = left_off_host();
    typed(&mut launchpad, DRAFT);
    press(&mut launchpad, Key::End);
    let mut chat = left_off_host();
    person_chat(&mut chat);
    let mut picker = left_off_host();
    give(&mut picker, Event::Own { command: Own::Theme });
    for (host, want) in [(&mut launchpad, b"fix the flaky?".as_slice()), (&mut chat, b"?"), (&mut picker, b"?")] {
        empty(&press(host, Key::Char('?')));
        assert_eq!(host.words(), want);
        assert!(!host.view.keys_shown());
    }
}

#[test]
fn the_keys_screen_ignores_list_and_box_keys() {
    let mut host = left_off_host();
    typed(&mut host, DRAFT);
    empty(&press(&mut host, Key::Down));
    empty(&press(&mut host, Key::Char('?')));
    let before = text(&mut host);
    for key in [Key::Char('n'), Key::Enter, Key::Up, Key::Tab, Key::Paste(b"another draft".as_slice().into())] {
        assert_eq!(host.event_of(&key), None);
        empty(&press(&mut host, key));
        assert!(host.view.keys_shown());
        assert_eq!(host.words(), DRAFT);
        assert_eq!(text(&mut host), before);
    }
}

#[test]
fn page_keys_scroll_the_keys_screen_not_the_list() {
    const NARROW: Size = Size { columns: 40, rows: 12 };
    let mut pages = left_off_host();
    let mut aliases = left_off_host();
    for host in [&mut pages, &mut aliases] {
        host.report(Report::Resize(NARROW));
        empty(&press(host, Key::Down));
        empty(&press(host, Key::Char('?')));
    }
    let top = pages.frame().print();
    assert_eq!(aliases.frame().print(), top);
    for (page, alias, at_top) in [(Key::PageDown, Key::Control(b'v'), false), (Key::PageUp, Key::Alt('v'), true)] {
        for (host, key) in [(&mut pages, page), (&mut aliases, alias)] {
            assert_eq!(host.event_of(&key), None, "{key:?}");
            empty(&press(host, key));
            assert!(host.view.keys_shown());
            assert_eq!(host.view.picked(), Some((FIRST, true)));
        }
        let shown = pages.frame().print();
        assert_eq!(shown == top, at_top);
        assert_eq!(aliases.frame().print(), shown);
        assert_eq!(pages.focus.scroll == 0, at_top);
        assert_eq!(aliases.focus.scroll, pages.focus.scroll);
    }
}

#[test]
fn ctrl_c_closes_from_the_keys_screen() {
    let mut host = left_off_host();
    empty(&press(&mut host, Key::Char('?')));
    assert!(press(&mut host, Key::Control(b'c')).close);
}

fn row_web(host: &mut Host, row: Row, address: &[u8], slash: bool) {
    close::pick_row(host, row);
    assert_eq!(host.event_of(&Key::Char('o')), Some(Event::Open { address: address.into() }));
    assert_eq!(press(host, Key::Char('o')).open.as_deref(), Some(address));
    assert_eq!(host.view.picked(), Some((row, true)));
    assert!(host.frame().cursor().is_none());
    if slash {
        key_words(host, "/web");
        assert_eq!(host.view.picked(), Some((row, false)));
        assert_eq!(press(host, Key::Enter).open.as_deref(), Some(address));
    }
}

#[test]
fn o_and_slash_open_share_the_picked_rows_web_address() {
    let mut chats = left_off_host();
    row_web(&mut chats, FIRST, b"http://127.0.0.1:8367/chats/9", false);
    // Goal Enter, Right and o are also covered together in events::a_goal_row_opens_its_page.
    let mut needs = waiting_at(false);
    let need = Row::Need { target: NeedTarget::Object(shared_question(&needs)) };
    give(&mut needs, Event::Tab { tab: Tab::Needs });
    row_web(&mut needs, need, b"http://127.0.0.1:8367/Project/needs", true);
    let mut team = talk::roles_host();
    give(&mut team, Event::Tab { tab: Tab::Team });
    row_web(&mut team, Row::Role { project: 3, task: 7 }, b"http://127.0.0.1:8367/Project/team?role=7", true);
}

#[test]
fn a_closed_chat_takes_only_its_chat_shortcuts() {
    const CLOSED: u64 = 10;
    const PROJECT: u32 = 3;
    let (mut host, watched) = watched_home(&home_tasks(false));
    let mut tasks = home_tasks(false);
    tasks.ended_mark = 1;
    let duties = delivery(&mut host, watched, &w::DeliveryValue::Tasks(tasks));
    let mut row = records::task_line_record_with_chip(chat_chip(CLOSED, b"Closed"));
    row.project = PROJECT;
    row.ended_at = Some(1);
    // The closed read asks for the same two row parts as live Chats.
    row.parts = List::from_boxed(Box::new([w::RowPart::Unknown, w::RowPart::Unknown]));
    let rows = pieces(&[row.encode(&w::CEILINGS).expect("closed row")]);
    read_reply(
        &mut host,
        read_exchange(&duties, "closed chats"),
        &w::ReadValue::Tasks(w::TaskPage {
            live: Box::default(),
            live_after: None,
            ended: w::EndedGroup::Rows(w::EndedRows { rows, after: None, cut: false }),
            ended_mark: 1,
        }),
    );
    let chats = host.root.pages().chats().expect("Chats open");
    assert_eq!(chats.closed_rows().first().map(|row| row.chip.task), Some(CLOSED));
    typed(&mut host, DRAFT);
    empty(&press(&mut host, Key::Up));
    empty(&press(&mut host, Key::Char('c')));
    empty(&press(&mut host, Key::Down));
    let closed = Row::Chat { task: CLOSED };
    assert_eq!(host.view.picked(), Some((closed, true)));
    empty(&press(&mut host, Key::Char('r')));
    assert_eq!(host.state().notice(), Some(&Notice::Keys));
    assert!(host.root.pages().chat_name().is_none());
    assert_eq!(host.event_of(&Key::Backspace), None);
    assert_eq!(host.event_of(&Key::Delete), None);
    assert_eq!(host.view.picked(), Some((closed, true)));
    empty(&press(&mut host, Key::Char('n')));
    assert_eq!(host.view.picked(), None);
    assert_eq!(host.words(), DRAFT);
    empty(&press(&mut host, Key::Up));
    assert_eq!(host.view.picked(), Some((closed, true)));
    empty(&press(&mut host, Key::Char('c')));
    assert_eq!(host.view.picked(), Some((LAST, true)), "hiding a picked closed chat picks the last open one");
}

#[test]
fn r_and_c_on_a_need_name_no_act() {
    let mut host = waiting_at(false);
    let row = Row::Need { target: NeedTarget::Object(shared_question(&host)) };
    give(&mut host, Event::Tab { tab: Tab::Needs });
    close::pick_row(&mut host, row);
    for key in [Key::Char('r'), Key::Char('c')] {
        host.tell(Told::Notice { notice: None });
        assert_eq!(host.event_of(&key), None);
        empty(&press(&mut host, key));
        assert_eq!(host.state().notice(), Some(&Notice::Keys));
        assert_eq!(host.view.picked(), Some((row, true)));
        assert!(!host.state().closed_chats_shown());
        assert!(host.root.pages().chat_name().is_none());
    }
}

fn waiting_host_with_draft() -> Host {
    let mut host = super::quit::waiting_host();
    typed(&mut host, DRAFT);
    empty(&press(&mut host, Key::End));
    host
}

#[test]
fn ctrl_g_in_a_chat_keeps_and_restores_its_caret() {
    use temper_client_tui::look;
    let mut host = waiting_host_with_draft();
    empty(&press(&mut host, Key::Left));
    let caret = host.focus.caret;
    let pick = first_waiting_pick(&host);
    for close in [Key::Control(b'g'), Key::Escape, Key::Control(b'p'), Key::Control(b'n')] {
        assert_eq!(host.event_of(&Key::Control(b'g')), Some(Event::Waiting { pick: Some(pick) }));
        empty(&press(&mut host, Key::Control(b'g')));
        assert!(host.frame().cursor().is_none());
        assert_eq!(host.state().waiting_pick(), Some(pick));
        let open = b"http://127.0.0.1:8367/tasks/10".as_slice();
        for key in [Key::Enter, Key::Char('o')] {
            assert_eq!(host.event_of(&key), Some(Event::Open { address: open.into() }));
            assert_eq!(press(&mut host, key).open.as_deref(), Some(open));
            assert_eq!(host.state().waiting_pick(), Some(pick));
        }
        for key in [Key::Right, Key::Tab, Key::Char('/'), Key::Char('x'), Key::Control(b't'), Key::Backspace] {
            assert_eq!(host.event_of(&key), None);
            empty(&press(&mut host, key));
            assert_eq!(host.state().waiting_pick(), Some(pick));
        }
        empty(&press(&mut host, close));
        assert!(host.frame().cursor().is_some());
        assert_eq!(host.focus.caret, caret);
        assert_eq!(host.words(), DRAFT);
        assert_eq!(host.state().waiting_pick(), None);
        assert!(host.tree().nodes().iter().any(|node| node.region == Some(look::WAITS_ON)));
    }
}

fn first_waiting_pick(host: &Host) -> temper_client_tui::WaitingPick {
    let conversation = host.root.pages().chat().unwrap().document;
    temper_client_tui::WaitingPick { conversation, task: crate::testing::quit::DELEGATE, index: 0 }
}

#[test]
fn up_and_ctrl_p_open_and_close_the_waiting_list() {
    let mut host = super::quit::waiting_host();
    let caret = host.focus.caret;
    let first = first_waiting_pick(&host);
    for key in [Key::Up, Key::Control(b'p')] {
        empty(&press(&mut host, key.clone()));
        assert_eq!(host.state().waiting_pick(), Some(first), "{key:?}");
        assert!(host.frame().cursor().is_none());
        empty(&press(&mut host, key));
        assert_eq!(host.state().waiting_pick(), None);
        assert!(host.frame().cursor().is_some());
        assert_eq!(host.focus.caret, caret);
        assert_eq!(host.words(), b"");
    }
}

#[test]
fn up_at_a_drafts_end_leaves_the_box_untouched() {
    let mut host = waiting_host_with_draft();
    let end = u32::try_from(DRAFT.len()).unwrap();
    for key in [Key::Up, Key::Control(b'p')] {
        empty(&press(&mut host, key));
        assert_eq!(host.state().waiting_pick(), None);
        assert_eq!(host.focus.caret, end);
        assert_eq!(host.words(), DRAFT);
    }
}

#[test]
fn waiting_opens_when_pressed_or_sent_and_closes_on_leaving() {
    for from_menu in [true, false] {
        let mut host = super::quit::waiting_host();
        if from_menu {
            typed(&mut host, b"/wai");
            host.frame();
            assert_eq!(host.event_of(&Key::Enter), Some(Event::Own { command: Own::Waiting }));
            empty(&press(&mut host, Key::Enter));
        } else {
            typed(&mut host, Own::Waiting.name());
            empty(&give(&mut host, Event::Send));
        }
        assert_eq!(host.words(), b"");
        assert!(host.view.waiting_focused());
        give(&mut host, Event::Back);
        assert_eq!(host.state().waiting_pick(), None);
        assert!(!host.view.waiting_focused());
    }
}
