//! Renaming through the host (temper/docs/design/client/tui/pages/chat.md, 1;
//! temper/docs/design/client/tui/pages/launchpad.md, 7).
use super::*;
use temper_client_domain::pages::chat_name;

const PROJECT: u32 = 3;
const CHAT: u64 = 4;
const NAME: &[u8] = b"A name. All of it";
const DRAFT: &[u8] = b"a thought in progress";
const RENAME: Event = Event::Own { command: Own::Rename };
const CANCEL: Event = Event::Act { act: Act::ChatName(chat_name::Act::Cancel) };

fn key(host: &mut Host, key: Key) -> Duties {
    host.frame();
    host.report(Report::Key(key))
}

fn no_send(duties: &Duties) {
    no_box_writes(duties);
    assert_eq!(sent_ask(duties), []);
}

fn launchpad() -> (Host, u64) {
    watched_home(&home_tasks(false))
}

fn chat() -> (Host, u64) {
    let (mut host, _, _) = signed_host(true);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let duties = admit_watches(&mut host, duties);
    let watched = watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT }));
    let mut task = close::task_with_name(CHAT, b"The spec's first line", false, None, Some(NAME));
    task.requester = w::Requester::Person(w::RequesterPerson { value: 7 });
    task.acts = close::offers(&[w::ActKind::Amend, w::ActKind::Stop, w::ActKind::Message]);
    let duties = delivery(&mut host, watched, &w::DeliveryValue::Task(Box::new(task)));
    admit(&mut host, duties);
    (host, watched)
}

fn rename_box(host: &mut Host, words: &[u8]) {
    assert_eq!(host.root.pages().chat_name().expect("editing a chat name").words(), words);
    host.frame();
    assert_eq!(host.focus.node, host.view.box_node());
    assert_eq!(host.focus.caret, u32::try_from(words.len()).unwrap());
    let field = host.tree().find(host.view.box_node().expect("the box")).expect("the field");
    assert_eq!(field.value.as_ref().unwrap().text.as_ref(), words);
}

fn edit(host: &mut Host, words: &[u8]) {
    no_send(&key(host, Key::Control(b'u')));
    no_send(&key(host, Key::Paste(words.into())));
    rename_box(host, words);
    assert!(!has_option(host, b"/new"), "a name is not a command prefix");
    assert_eq!(host.event_of(&Key::Enter), Some(Event::Send));
}

fn save(host: &mut Host, task: u64, words: &[u8]) -> skein_lib::Token {
    let duties = key(host, Key::Enter);
    let mut duties = stored(host, duties);
    if sent_ask(&duties).is_empty() {
        let at = host.env.now.saturating_add(host.env.limits.client.domain.requests.first);
        host.clocks(at, host.env.wall);
        duties.asked.extend(host.report(Report::Due).asked);
    }
    let asks = sent_ask(&duties);
    let [(exchange, w::Ask::Amend(amend))] = asks.as_slice() else { panic!("one amendment: {asks:?}") };
    assert_eq!((amend.project, amend.task), (PROJECT, task));
    assert_eq!(amend.revision, None);
    assert_eq!(amend.reason.as_ref(), b"Chat renamed");
    assert_eq!(
        amend.change,
        w::Amendment {
            addressed: None,
            spec: None,
            wake: None,
            dependencies: None,
            authority: None,
            instructions: None,
            tracked: None,
            llm: None,
            name: Some(words.into()),
        }
    );
    *exchange
}

#[test]
fn a_launchpad_rename_keeps_the_row_picked_and_draws_the_answered_name() {
    let (mut host, watched) = launchpad();
    let row = Row::Chat { task: NEWEST };
    // Help opened from the row includes the command specific to that row.
    no_send(&key(&mut host, Key::Down));
    key_words(&mut host, "/help");
    no_send(&key(&mut host, Key::Enter));
    assert!(text(&mut host).contains("Rename this chat"));
    assert_eq!(host.view.picked(), Some((row, true)));

    assert_eq!(host.event_of(&Key::Char('r')), Some(RENAME));
    no_send(&key(&mut host, Key::Char('r')));
    rename_box(&mut host, b"Newest");
    assert_eq!(host.view.picked(), Some((row, false)));
    no_send(&key(&mut host, Key::Escape));
    assert_eq!(host.view.picked(), Some((row, true)));

    key_words(&mut host, "/re");
    assert_eq!(host.event_of(&Key::Enter), Some(RENAME));
    no_send(&key(&mut host, Key::Enter));
    rename_box(&mut host, b"Newest");
    assert_eq!(host.view.picked(), Some((row, false)));
    assert!(host.tree().nodes().iter().any(|node| node.styles.as_slice().contains(&temper_client_tui::look::PICKED)));
    edit(&mut host, b"/new");
    edit(&mut host, b"/x");
    let exchange = save(&mut host, NEWEST, b"/x");
    let value = w::DocumentOutcome::Amended(w::OutcomeAmended { task: NEWEST });
    let outcome = w::Outcome::Document(w::OutcomeDocument { value });
    reply(&mut host, exchange, final_bytes(&w::Final::Done(w::Done { outcome })));
    assert!(host.root.pages().chat_name().is_none());
    assert_eq!(host.view.picked(), Some((row, true)));
    assert_eq!(host.words(), b"");
    assert!(host.frame().cursor().is_none());
    assert!(text(&mut host).contains("Newest  "));

    let chip = close::task_with_name(NEWEST, b"Newest", false, None, Some(b"/x")).chip;
    let mut line = records::task_line_record_with_chip(chip);
    line.project = PROJECT;
    line.last_activity = 2;
    let tasks =
        w::Tasks { live_tail: None, ended_mark: 0, rows: pieces(&[line.encode(&w::CEILINGS).unwrap()]), more: false };
    delivery(&mut host, watched, &w::DeliveryValue::Tasks(tasks_with_parts(&tasks, 2)));
    let frame = text(&mut host);
    assert!(frame.contains("/x  "), "{frame}");
    assert!(!frame.contains("Newest  "), "{frame}");
    assert_eq!(host.view.picked(), Some((row, true)));
}

#[test]
fn escape_from_a_chat_rename_restores_the_message_without_stopping_the_turn() {
    let (mut host, _) = chat();
    typed(&mut host, DRAFT);
    host.frame();
    assert_eq!(host.event_of(&Key::Escape), Some(Event::Command { command: Command::Pause }));
    no_send(&give(&mut host, RENAME));
    rename_box(&mut host, NAME);
    no_send(&key(&mut host, Key::Control(b'u')));
    assert!(text(&mut host).contains("New name for T4 · Enter renames · Esc keeps it"));
    edit(&mut host, b"Discard this name");
    assert_eq!(host.event_of(&Key::Escape), Some(CANCEL));
    no_send(&key(&mut host, Key::Escape));
    assert!(host.root.pages().chat_name().is_none());
    assert_eq!(host.words(), DRAFT);
    assert_eq!(host.focus.node, host.view.box_node());
    assert!(text(&mut host).contains("A name. All of it T4"));
}

#[test]
fn a_refused_chat_rename_keeps_the_edit_and_notices_each_answer_once() {
    let (mut host, _) = chat();
    typed(&mut host, b"/rename");
    no_send(&give(&mut host, Event::Send)); // Whole, without pressing a menu item.
    rename_box(&mut host, NAME);
    edit(&mut host, b"/x");
    for _ in [0, 1] {
        let exchange = save(&mut host, CHAT, b"/x");
        let refused = w::Final::Refused(w::Refused { refusal: w::Refusal::NotOffered, at: None });
        let duties = reply(&mut host, exchange, final_bytes(&refused));
        stored(&mut host, duties);
        rename_box(&mut host, b"/x");
        assert!(text(&mut host).contains("This act is not offered"));
        let end = host.notice_end.expect("notice expires");
        host.clocks(end, host.env.wall);
        host.report(Report::Due);
        assert!(host.state().notice().is_none(), "do not repeat the refusal on later reports");
        assert!(host.root.pages().chat_name().unwrap().refusal().is_some());
    }
}

#[test]
fn leaving_a_chat_drops_the_rename_without_sending_the_name() {
    let (mut host, _) = chat();
    typed(&mut host, DRAFT);
    no_send(&give(&mut host, RENAME));
    edit(&mut host, b"A different name");
    no_send(&key(&mut host, Key::Home));
    assert_eq!(host.event_of(&Key::Left), Some(Event::Back));
    no_send(&key(&mut host, Key::Left));
    assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
    assert!(host.root.pages().chat_name().is_none());
    no_send(&give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } }));
    assert_eq!(host.words(), DRAFT);
}

#[test]
fn escape_from_a_launchpad_rename_returns_to_the_row_and_keeps_the_draft() {
    let (mut host, _) = launchpad();
    typed(&mut host, DRAFT);
    no_send(&key(&mut host, Key::Up));
    no_send(&give(&mut host, RENAME));
    edit(&mut host, b"Discard this name");
    no_send(&key(&mut host, Key::Escape));
    assert!(host.root.pages().chat_name().is_none());
    assert_eq!(host.view.picked(), Some((Row::Chat { task: NEWEST }, true)));
    assert_eq!(host.words(), DRAFT);
    assert!(host.frame().cursor().is_none());
}
