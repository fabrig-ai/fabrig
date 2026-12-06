//! Renaming through the host (temper/docs/design/client/tui/pages/chat.md, 1;
//! temper/docs/design/client/tui/pages/keys.md, 4–5).
use super::*;
use temper_client_domain::pages::chat_name;

const PROJECT: u32 = 3;
const CHAT: u64 = 4;
const TITLE: &[u8] = b"A name. All of it";
const SHORT_TITLE: &[u8] = b"A name.";
const DRAFT: &[u8] = b"a thought in progress";
const RENAME: Event = Event::Own { command: Own::Rename };
const CANCEL: Event = Event::Act { act: Act::ChatName(chat_name::Act::Cancel) };
const ROW: Row = Row::Chat { task: NEWEST };
const ROW_TITLE: &[u8] = b"Rename the billing tables";
const ROW_DRAFT: &[u8] = b"fix the flaky";
const LEDGER: &[u8] = b"Ledger tables";
const ROW_HINT: &str = "New name · Enter renames · Esc keeps it";

fn key(host: &mut Host, key: Key) -> Duties {
    host.frame();
    host.report(Report::Key(key))
}

fn no_send(duties: &Duties) {
    no_box_writes(duties);
    assert_eq!(sent_ask(duties), []);
}

pub(super) fn row_tasks(title: &[u8], ended: bool) -> w::Tasks {
    let chip = close::task_with_title(NEWEST, title, ended, None).chip;
    let mut line = records::task_line_record_with_chip(chip);
    line.project = PROJECT;
    line.last_activity = 2;
    line.ended_at = ended.then_some(2);
    let tasks =
        w::Tasks { live_tail: None, ended_mark: 0, rows: pieces(&[line.encode(&w::CEILINGS).unwrap()]), more: false };
    tasks_with_parts(&tasks, 2)
}

fn launchpad() -> (Host, u64) {
    watched_home(&row_tasks(ROW_TITLE, false))
}

fn open_row(host: &mut Host) {
    key(host, Key::Down);
    give(host, RENAME);
}

fn drafted_row() -> (Host, u64) {
    let (mut host, watched) = launchpad();
    typed(&mut host, ROW_DRAFT);
    open_row(&mut host);
    (host, watched)
}

pub(super) fn replace_name(host: &mut Host, words: &[u8]) {
    no_send(&key(host, Key::Control(b'e')));
    no_send(&key(host, Key::Control(b'u')));
    no_send(&key(host, Key::Paste(words.into())));
}

fn field_value(host: &Host, node: Option<skein_ui::NodeId>) -> &[u8] {
    host.tree().find(node.expect("the field is drawn")).unwrap().value.as_ref().unwrap().text.as_ref()
}

fn launched_rename(host: &mut Host, box_words: &[u8]) {
    let frame = text(host);
    assert!(frame.lines().any(|line| line.trim_end() == " ❯ Rename the billing tables"), "{frame}");
    assert!(frame.contains(ROW_HINT), "{frame}");
    assert_eq!(host.focus.node, host.view.row_name_node());
    assert_eq!(host.focus.caret, 0);
    assert_eq!(field_value(host, host.view.box_node()), box_words);
    assert_eq!(host.view.picked(), Some((ROW, true)));
}

fn chat() -> (Host, u64) {
    let (mut host, _, _) = signed_host(true);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let duties = admit_watches(&mut host, duties);
    let watched = watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT }));
    let mut task = close::task_with_title(CHAT, TITLE, false, None);
    task.requester = w::Requester::Person(w::RequesterPerson { value: 7 });
    task.acts = close::offers(&[w::ActKind::Amend, w::ActKind::Stop, w::ActKind::Message]);
    let duties = delivery(&mut host, watched, &w::DeliveryValue::Task(Box::new(task)));
    admit(&mut host, duties);
    (host, watched)
}

fn rename_box(host: &mut Host, words: &[u8], caret: usize) {
    assert_eq!(host.root.pages().chat_name().expect("editing a chat name").words(), words);
    host.frame();
    assert_eq!(host.focus.node, host.view.box_node());
    assert_eq!(usize::try_from(host.focus.caret).unwrap(), caret);
    assert_eq!(field_value(host, host.view.box_node()), words);
}

fn edit(host: &mut Host, words: &[u8]) {
    replace_name(host, words);
    rename_box(host, words, words.len());
    assert!(!has_option(host, b"/new"), "a name is not a command prefix");
    assert_eq!(host.event_of(&Key::Enter), Some(Event::Send));
}

pub(super) fn save(host: &mut Host, task: u64, words: &[u8]) -> skein_lib::Token {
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
            cadence: None,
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
fn help_on_a_picked_row_lists_rename() {
    let (mut host, _) = launchpad();
    no_send(&key(&mut host, Key::Down));
    key_words(&mut host, "/help");
    no_send(&key(&mut host, Key::Enter));
    assert!(text(&mut host).contains("Rename this chat"));
    assert_eq!(host.view.picked(), Some((ROW, true)));
}

#[test]
fn typed_rename_moves_from_the_box_to_the_row() {
    for command in ["/rename", "/re"] {
        let (mut host, _) = launchpad();
        no_send(&key(&mut host, Key::Down));
        key_words(&mut host, command);
        assert_eq!(host.event_of(&Key::Enter), Some(RENAME));
        no_send(&key(&mut host, Key::Enter));
        launched_rename(&mut host, b"");
        assert!(text(&mut host).contains("What do you want to do in "));
    }
}

#[test]
fn r_opens_the_row_name_field_until_escape() {
    let (mut host, _) = launchpad();
    no_send(&key(&mut host, Key::Down));
    assert_eq!(host.event_of(&Key::Char('r')), Some(RENAME));
    no_send(&key(&mut host, Key::Char('r')));
    launched_rename(&mut host, b"");
    no_send(&key(&mut host, Key::Escape));
    assert_eq!(host.view.row_name_node(), None);
    assert_eq!(host.view.picked(), Some((ROW, true)));
}

#[test]
fn a_rename_event_opens_the_row_without_replacing_the_draft() {
    let (mut host, _) = drafted_row();
    launched_rename(&mut host, ROW_DRAFT);
}

#[test]
fn ctrl_k_clears_the_prefilled_row_name_in_one_key() {
    let (mut host, _) = launchpad();
    key(&mut host, Key::Down);
    key(&mut host, Key::Char('r'));
    no_send(&key(&mut host, Key::Control(b'k')));
    assert_eq!(field_value(&host, host.view.row_name_node()), b"");
    no_send(&key(&mut host, Key::Paste(LEDGER.into())));
    save(&mut host, NEWEST, LEDGER);
}

#[test]
fn ctrl_k_clears_the_prefilled_chat_name_in_one_key() {
    let (mut host, _) = chat();
    give(&mut host, RENAME);
    no_send(&key(&mut host, Key::Control(b'k')));
    rename_box(&mut host, b"", 0);
    no_send(&key(&mut host, Key::Paste(LEDGER.into())));
    save(&mut host, CHAT, LEDGER);
}

pub(super) fn amended(host: &mut Host, exchange: skein_lib::Token, task: u64) -> Duties {
    let value = w::DocumentOutcome::Amended(w::OutcomeAmended { task });
    let outcome = w::Outcome::Document(w::OutcomeDocument { value });
    reply(host, exchange, final_bytes(&w::Final::Done(w::Done { outcome })))
}

#[test]
fn a_launchpad_rename_keeps_the_row_picked_and_draws_the_answered_name() {
    let (mut host, watched) = drafted_row();
    replace_name(&mut host, LEDGER);
    assert_eq!(field_value(&host, host.view.row_name_node()), LEDGER);
    assert_eq!(field_value(&host, host.view.box_node()), ROW_DRAFT);
    let exchange = save(&mut host, NEWEST, LEDGER);
    amended(&mut host, exchange, NEWEST);
    assert!(host.root.pages().chat_name().is_none());
    assert!(text(&mut host).contains("❯ Rename the billing tables  "));

    delivery(&mut host, watched, &w::DeliveryValue::Tasks(row_tasks(LEDGER, false)));
    let frame = text(&mut host);
    assert!(frame.contains("❯ Ledger tables  "), "{frame}");
    assert_eq!(host.view.picked(), Some((ROW, true)));
    assert_eq!(host.words(), ROW_DRAFT);
    assert!(host.frame().cursor().is_none());
}

#[test]
fn escape_from_a_chat_rename_restores_the_message_without_stopping_the_turn() {
    let (mut host, _) = chat();
    typed(&mut host, DRAFT);
    host.frame();
    assert_eq!(host.event_of(&Key::Escape), Some(Event::Command { command: Command::Pause }));
    no_send(&give(&mut host, RENAME));
    rename_box(&mut host, SHORT_TITLE, 0);
    no_send(&key(&mut host, Key::Control(b'k')));
    assert!(text(&mut host).contains("New name for T4 · Enter renames · Esc keeps it"));
    edit(&mut host, b"Discard this name");
    assert_eq!(host.event_of(&Key::Escape), Some(CANCEL));
    no_send(&key(&mut host, Key::Escape));
    assert!(host.root.pages().chat_name().is_none());
    assert_eq!(host.words(), DRAFT);
    let shown = text(&mut host);
    assert_eq!(host.focus.node, host.view.box_node());
    assert_eq!(usize::try_from(host.focus.caret).unwrap(), DRAFT.len());
    assert!(shown.contains(" A name. ──"), "{shown}");
}

#[test]
fn a_refused_chat_rename_keeps_the_edit_and_notices_each_answer_once() {
    let (mut host, _) = chat();
    typed(&mut host, b"/rename");
    no_send(&give(&mut host, Event::Send)); // Whole, without pressing a menu item.
    rename_box(&mut host, SHORT_TITLE, 0);
    edit(&mut host, b"/x");
    for _ in [0, 1] {
        let exchange = save(&mut host, CHAT, b"/x");
        let refused = w::Final::Refused(w::Refused { refusal: w::Refusal::NotOffered, at: None });
        let duties = reply(&mut host, exchange, final_bytes(&refused));
        stored(&mut host, duties);
        rename_box(&mut host, b"/x", b"/x".len());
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
    let (mut host, _) = drafted_row();
    replace_name(&mut host, b"Discard this name");
    no_send(&key(&mut host, Key::Escape));
    assert!(host.root.pages().chat_name().is_none());
    assert!(text(&mut host).contains("❯ Rename the billing tables  "));
    assert_eq!(host.view.picked(), Some((ROW, true)));
    assert_eq!(host.words(), ROW_DRAFT);
    assert!(host.frame().cursor().is_none());
}

#[test]
fn an_empty_or_unchanged_row_name_sends_nothing() {
    for words in [b"".as_slice(), ROW_TITLE] {
        let (mut host, _) = drafted_row();
        replace_name(&mut host, words);
        no_send(&key(&mut host, Key::Enter));
        assert!(host.root.pages().chat_name().is_none());
        assert_eq!(host.view.picked(), Some((ROW, true)));
        assert_eq!(host.words(), ROW_DRAFT);
        assert!(host.frame().cursor().is_none());
    }
}

#[test]
fn a_refused_row_rename_keeps_the_edit_and_shows_why() {
    let (mut host, _) = drafted_row();
    replace_name(&mut host, LEDGER);
    let exchange = save(&mut host, NEWEST, LEDGER);
    let refused = w::Final::Refused(w::Refused { refusal: w::Refusal::NotOffered, at: None });
    let duties = reply(&mut host, exchange, final_bytes(&refused));
    stored(&mut host, duties);
    let frame = text(&mut host);
    assert!(frame.contains("This act is not offered"), "{frame}");
    assert!(!frame.contains(ROW_HINT), "the notice replaces the hint: {frame}");
    assert_eq!(field_value(&host, host.focus.node), LEDGER);
    assert_eq!(host.focus.node, host.view.row_name_node());
    assert_eq!(usize::try_from(host.focus.caret).unwrap(), LEDGER.len());
    assert_eq!(host.words(), ROW_DRAFT);
}

#[test]
fn a_chat_ending_elsewhere_returns_focus_to_the_box() {
    let (mut host, watched) = drafted_row();
    host.tell(Told::ClosedChats { shown: true });
    replace_name(&mut host, LEDGER);
    no_send(&delivery(&mut host, watched, &w::DeliveryValue::Tasks(row_tasks(ROW_TITLE, true))));
    assert!(host.root.pages().chat_name().is_none());
    assert_eq!(host.view.picked(), None);
    assert_eq!(host.view.row_name_node(), None);
    assert!(host.frame().cursor().is_some());
    assert_eq!(host.focus.node, host.view.box_node());
    assert_eq!(host.words(), ROW_DRAFT);
}

#[test]
fn list_navigation_leaves_the_row_name_field_focused() {
    let (mut host, _) = drafted_row();
    let field = host.view.row_name_node();
    for keypress in [Key::Up, Key::Down, Key::Tab, Key::BackTab, Key::Control(b'p'), Key::Control(b'n')] {
        no_send(&key(&mut host, keypress));
        host.frame();
        assert_eq!(host.view.tab(), Some(temper_client_tui::Tab::Chats));
        assert_eq!(host.focus.node, field);
        assert_eq!(field_value(&host, field), ROW_TITLE);
    }
}

#[test]
fn row_name_edits_at_the_caret_without_opening_commands() {
    let (mut host, _) = drafted_row();
    replace_name(&mut host, b"/neX");
    no_send(&key(&mut host, Key::Control(b'b')));
    no_send(&key(&mut host, Key::Delete));
    no_send(&key(&mut host, Key::Char('w')));
    assert_eq!(field_value(&host, host.view.row_name_node()), b"/new");
    assert!(!has_option(&host, b"/new"));
    assert_eq!(host.words(), ROW_DRAFT);
}
