//! Returning to the launchpad (temper/docs/design/client/tui/pages/launchpad.md, 7).
use super::*;

const HOME_WORDS: &[u8] = b"home draft";
const CHAT_WORDS: &[u8] = b"chat draft";
const HOME: Address = Address::Home { project: 3 };
const DESIGN: u64 = 7; // The session in close::design_chat.

fn go(task: u64) -> Event {
    Event::Act { act: Act::Go { address: Address::Chat { task } } }
}

fn chat_with_home_words() -> Host {
    let mut host = started_launchpad();
    typed(&mut host, HOME_WORDS);
    let duties = give(&mut host, go(OLDER));
    admit(&mut host, duties);
    host
}

fn left(host: &mut Host) -> Duties {
    host.frame();
    host.report(Report::Key(Key::Home));
    assert_eq!(host.event_of(&Key::Left), Some(Event::Back));
    let duties = host.report(Report::Key(Key::Left));
    assert_eq!(host.root.pages().address(), &HOME);
    duties
}

fn left_off_watch(host: &mut Host, duties: Duties) -> u64 {
    let mut duties = admit(host, duties);
    for _ in 0..host.env.limits.client.domain.watches {
        if let Some(open) = all_openings(&duties).into_iter().find(|open| {
            open.subject.owner == w::Owner::Jig
                && matches!(
                    w::Subject::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).expect("subject"),
                    w::Subject::Tasks(tasks) if tasks.query.project == Some(3) && tasks.query.parts.is_empty() && tasks.query.label == Some(8)
                )
        }) {
            return open.watch;
        }
        let due = root::next_deadline(&host.root).expect("launchpad watch retry");
        host.clocks(due, host.env.wall);
        let again = host.report(Report::Due);
        duties.asked.extend(admit(host, again).asked);
    }
    panic!("the launchpad reads the project’s chats")
}

fn left_off(host: &mut Host, watched: u64, tasks: &w::Tasks) {
    let duties = delivery(host, watched, &w::DeliveryValue::Tasks(tasks_with_parts(tasks, 0)));
    admit(host, duties);
}

fn picked(host: &mut Host, task: u64, title: &str, words: &[u8]) {
    assert_eq!(host.view.picked(), Some((Row::Chat { task }, true)));
    assert_eq!(host.words(), words);
    let field = host.tree().find(host.view.box_node().expect("composer")).expect("box node");
    assert!(field.styles.as_slice().contains(&temper_client_tui::look::HINT));
    assert!(host.frame().cursor().is_none());
    assert!(text(host).lines().any(|line| line.starts_with(&format!(" ❯ {title}"))));
    assert_eq!(host.event_of(&Key::Enter), Some(go(task)));
    let mut appended = words.to_vec();
    appended.push(b'x');
    assert_eq!(host.event_of(&Key::Char('x')), Some(Event::Typed { value: appended.into() }));
}

#[test]
fn back_picks_the_older_chat_and_enter_reopens_it_with_its_words() {
    let mut host = chat_with_home_words();
    typed(&mut host, CHAT_WORDS);
    let duties = left(&mut host);
    assert_eq!(host.view.picked(), None, "no row has been read yet");
    let watched = left_off_watch(&mut host, duties);
    left_off(&mut host, watched, &home_tasks(false));
    picked(&mut host, OLDER, "Older, a chat", HOME_WORDS);
    let duties = host.report(Report::Key(Key::Enter));
    watch(&duties, &w::Subject::Task(w::SubjectTask { task: OLDER }));
    assert_eq!(host.root.pages().address(), &Address::Chat { task: OLDER });
    assert_eq!(host.words(), CHAT_WORDS);
    assert!(host.frame().cursor().is_some());
}

fn design_rows() -> w::Tasks {
    let mut row = records::task_line_record();
    row.chip = reply_chip(7, b"Choices");
    row.project = 3;
    row.last_activity = 1;
    row.ended_at = None;
    row.parts = List::with_capacity(0);
    let mut writer = Writer::new(row.measure(&w::CEILINGS).unwrap().try_into().unwrap());
    row.write(&w::CEILINGS, &mut writer).unwrap();
    w::Tasks { live_tail: None, ended_mark: 0, rows: pieces(&[writer.finish()]), more: false }
}

#[test]
fn back_picks_the_design_session_and_typing_resumes_the_launchpad_box() {
    let mut host = close::design_chat();
    // Leave the start delay in this fixture: the rows can arrive before they are drawn.
    let duties = left(&mut host);
    let watched = left_off_watch(&mut host, duties);
    left_off(&mut host, watched, &design_rows());
    assert!(text(&mut host).contains("Reading Project…"));
    assert_eq!(host.view.picked(), None);
    finish_launchpad_wait(&mut host);
    picked(&mut host, DESIGN, "Choices, a chat", b"");
    host.report(Report::Key(Key::Char('x')));
    assert_eq!(host.view.picked(), None);
    assert_eq!(host.words(), b"x");
    assert!(host.frame().cursor().is_some());
}

#[test]
fn back_without_a_row_draws_the_box_and_does_not_pick_on_later_updates() {
    for ended in [false, true] {
        let mut host = if ended { close::ended_chat() } else { chat_with_home_words() };
        finish_launchpad_wait(&mut host);
        let duties = left(&mut host);
        let watched = left_off_watch(&mut host, duties);
        let rows = home_tasks(false);
        let empty = w::Tasks { live_tail: None, ended_mark: 0, rows: Box::default(), more: false };
        left_off(&mut host, watched, if ended { &rows } else { &empty });
        assert_eq!(host.view.picked(), None);
        assert!(host.frame().cursor().is_some());
        if !ended {
            left_off(&mut host, watched, &rows);
            assert_eq!(host.view.picked(), None, "an answered empty read settles the return");
            assert!(host.frame().cursor().is_some());
        }
    }
}

#[test]
fn a_key_before_the_left_off_read_keeps_focus_in_the_box() {
    let mut host = chat_with_home_words();
    let duties = left(&mut host);
    let watched = left_off_watch(&mut host, duties);
    // Even a key with no event cancels the want.
    assert_eq!(host.event_of(&Key::Home), None);
    host.report(Report::Key(Key::Home));
    left_off(&mut host, watched, &home_tasks(false));
    assert!(text(&mut host).contains("Older, a chat"));
    assert_eq!(host.view.picked(), None);
    assert_eq!(host.words(), HOME_WORDS);
    assert!(host.frame().cursor().is_some());
}

#[test]
fn new_keeps_the_box_and_ctrl_n_and_ctrl_p_go_round() {
    let mut host = chat_with_home_words();
    host.frame();
    host.report(Report::Key(Key::Paste(b"/new".as_slice().into())));
    host.frame();
    let duties = host.report(Report::Key(Key::Enter));
    assert_eq!(host.root.pages().address(), &HOME);
    let watched = left_off_watch(&mut host, duties);
    left_off(&mut host, watched, &home_tasks(false));
    assert_eq!(host.view.picked(), None, "/new does not want a row");
    assert!(host.frame().cursor().is_some());
    for (key, row) in [(Key::Control(b'n'), Some(Row::Chat { task: NEWEST })), (Key::Control(b'p'), None)] {
        assert_eq!(host.event_of(&key), Some(Event::Picked { row }));
        host.report(Report::Key(key));
        assert_eq!(host.view.picked(), row.map(|row| (row, true)));
        assert_eq!(host.words(), HOME_WORDS);
        assert_eq!(host.frame().cursor().is_none(), row.is_some());
    }
}
