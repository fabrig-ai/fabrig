//! Giving, sending and saving a chat's files (temper/docs/design/client/tui/host.md, 1).
use super::{copy, copy_start, *};
use crate::host::Save;
use root::pages::chat::files::{AttachmentNotice, FILE_BYTES};
use skein_lib::Token;
use temper_client_protocol_wire::v1 as f;

const PATH: &[u8] = b"/data/a.txt";
const NAME: &[u8] = b"a.txt";
const CONTENTS: &[u8] = b"hello";
pub(super) const SIZE: u32 = 5; // CONTENTS' five bytes.
const WORDS: &[u8] = b"Look at this file";
const FILE: u64 = 3;
const SEND: &[u8] = b"/send";
const FILES: &[u8] = b"/files";
const TWO_WORDS: &[u8] = b"two words.txt";
const ALT_SLASH: Key = Key::Alt('/');

pub(super) fn press(host: &mut Host, key: Key) -> Duties {
    host.frame();
    let duties = host.report(Report::Key(key));
    stored(host, duties)
}

fn enter(host: &mut Host) -> Duties {
    press(host, Key::Enter)
}

fn read_path(host: &mut Host, path: &[u8]) -> Duties {
    typed(host, &[b"/send ", path].concat());
    enter(host)
}

fn read(host: &mut Host) -> Duties {
    read_path(host, PATH)
}

fn whole(name: &[u8]) -> Report {
    Report::Read(root::Given::Whole { name: name.into(), bytes: CONTENTS.into() })
}

fn attachments(host: &Host) -> Vec<(&[u8], u32)> {
    host.root.pages().chat().expect("copy chat").attachments().iter().map(|file| (file.name(), file.size())).collect()
}

fn path_box(host: &Host) -> Option<&[u8]> {
    let node = host.tree().find(host.view.box_node()?)?;
    if node.name.as_deref() != Some(b"File path") {
        return None;
    }
    Some(&node.value.as_ref()?.text)
}

fn slash_menu(host: &mut Host) -> Vec<Box<[u8]>> {
    press(host, Key::Char('/'));
    menu_items(host)
}

fn menu_items(host: &Host) -> Vec<Box<[u8]>> {
    host.tree()
        .nodes()
        .iter()
        .filter(|node| node.role == skein_ui::Role::MenuItem)
        .filter_map(|node| node.name.clone())
        .collect()
}

pub(super) fn attached() -> Host {
    attached_with_task().0
}

pub(super) fn attached_with_task() -> (Host, u64) {
    let (mut host, task_watch) = copy::composing_copy_with_task(&[]);
    read(&mut host);
    host.report(whole(NAME));
    (host, task_watch)
}

#[test]
fn send_path_clears_the_box_and_only_asks_to_read() {
    let mut host = copy::composing_copy_host();
    let mut duties = read(&mut host);
    assert_eq!(duties.read.take().as_deref(), Some(PATH));
    empty(&duties);
    assert_eq!(host.words(), b"");
}

#[test]
fn slash_and_help_discover_file_commands_in_a_copy() {
    let cases: [(fn() -> Host, bool); 2] = [(copy::composing_copy_host, true), (waiting_host, false)];
    for (open, offered) in cases {
        let mut host = open();
        let slash = slash_menu(&mut host);
        press(&mut host, Key::Escape);
        typed(&mut host, b"/help");
        enter(&mut host);
        let help = text(&mut host);
        assert_eq!(slash.iter().any(|name| name.as_ref() == SEND), offered);
        assert_eq!(slash.iter().any(|name| name.as_ref() == FILES), offered);
        assert_eq!(help.contains("Attach a file to your next message"), offered, "{help}");
        assert_eq!(help.contains("Files from chat"), offered, "{help}");
        assert_eq!(help.contains("Alt-/  File commands"), offered, "{help}");
    }
}

#[test]
fn unavailable_send_paths_explain_without_disclosing_the_path() {
    let composers: [fn() -> Host; 2] = [|| signed_host(true).0, waiting_host];
    for open in composers {
        let mut host = open();
        let duties = read(&mut host);
        assert!(duties.read.is_none());
        assert_eq!(sent_ask(&duties), []);
        assert_eq!(copy_start::forge_writes(&duties), []);
        assert!(text(&mut host).contains("/send is only available in an open chat that takes attachments"));
    }
}

fn file_menu_over_draft() -> Host {
    let mut host = copy::composing_copy_host();
    typed(&mut host, WORDS);
    press(&mut host, Key::Home);
    press(&mut host, Key::Right);
    press(&mut host, ALT_SLASH);
    host
}

#[test]
fn alt_slash_only_lists_files_and_restores_the_caret() {
    let mut host = file_menu_over_draft();
    let entries = menu_items(&host);
    let box_id = host.view.box_node();
    press(&mut host, Key::Escape);
    host.frame();
    assert_eq!(entries, [Box::<[u8]>::from(SEND), Box::<[u8]>::from(FILES)]);
    assert_eq!((host.words(), host.focus.caret, host.focus.node), (WORDS, 1, box_id));
    assert_eq!(menu_items(&host), []);
}

#[test]
fn the_path_prompt_returns_to_the_middle_of_the_draft() {
    for done in [None, Some(whole(TWO_WORDS))] {
        let mut host = file_menu_over_draft();
        enter(&mut host);
        press(&mut host, Key::Paste(TWO_WORDS.into()));
        let duties = enter(&mut host);
        let reading = text(&mut host);
        if let Some(done) = done {
            empty(&host.report(done));
        } else {
            empty(&press(&mut host, Key::Escape));
        }
        assert_eq!(duties.read.as_deref(), Some(TWO_WORDS));
        assert!(sent_ask(&duties).is_empty() && copy_start::forge_writes(&duties).is_empty());
        assert!(reading.contains("Reading two words.txt…"), "{reading}");
        assert_eq!((host.words(), host.focus.caret, host.focus.node), (WORDS, 1, host.view.box_node()));
        assert_eq!(path_box(&host), None);
    }
}

#[test]
fn pasting_a_path_in_the_composer_does_not_read_it() {
    let mut host = copy::composing_copy_host();
    let pasted = press(&mut host, Key::Paste(TWO_WORDS.into()));
    assert!(pasted.read.is_none());
    assert_eq!(host.words(), TWO_WORDS);
    assert_eq!(attachments(&host), []);
}

#[test]
fn a_whole_read_attaches_its_name_and_size() {
    let mut host = attached();
    let frame = text(&mut host);
    let lines: Vec<_> = frame.lines().collect();
    let name = lines.iter().position(|line| line.contains("a.txt · 5 bytes")).expect("attachment name and size");
    let message = lines.iter().position(|line| line.contains('❯')).expect("message box");
    let hint = lines
        .iter()
        .position(|line| line.contains("Add a message or press Enter to send the file"))
        .expect("send hint");
    assert!(name < message && message < hint, "{frame}");
    assert_eq!(attachments(&host), [(NAME, SIZE)]);
}

#[test]
fn a_read_past_the_bound_names_the_unattached_file() {
    let mut host = copy::composing_copy_host();
    read(&mut host);
    let size = u64::from(FILE_BYTES) + 1;
    host.report(Report::Read(root::Given::Past { name: NAME.into(), size }));
    let chat = host.root.pages().chat().expect("copy chat");
    assert!(chat.attachments().is_empty());
    assert_eq!(chat.attachment_notices(), [AttachmentNotice::Past { name: NAME.into(), size }]);
}

const FILLER: [&[u8]; 3] = [b"second.txt", b"third.txt", b"fourth.txt"];

fn full_composer() -> Host {
    let mut host = attached();
    for name in FILLER {
        read_path(&mut host, name);
        host.report(whole(name));
    }
    host
}

#[test]
fn each_read_or_admission_failure_leaves_the_path_editable() {
    let too_large = u64::from(FILE_BYTES) + 1;
    for (name, file, reason) in [
        (
            b"missing.txt".as_slice(),
            root::Given::Unread { name: b"missing.txt".as_slice().into() },
            "could not read a regular file",
        ),
        (
            b".hidden".as_slice(),
            root::Given::Whole { name: b".hidden".as_slice().into(), bytes: CONTENTS.into() },
            "a file's name is 1 to 128 bytes of UTF-8",
        ),
        (
            b"large.txt".as_slice(),
            root::Given::Past { name: b"large.txt".as_slice().into(), size: too_large },
            "1048577 bytes exceeds the attachment size limit",
        ),
        (
            b"fifth.txt".as_slice(),
            root::Given::Whole { name: b"fifth.txt".as_slice().into(), bytes: CONTENTS.into() },
            "already attached 4 files",
        ),
    ] {
        let mut host = full_composer();
        read_path(&mut host, name);
        host.report(Report::Read(file));
        let frame = text(&mut host);
        let failed_value = path_box(&host).map(Box::<[u8]>::from);
        press(&mut host, Key::Control(b'u'));
        press(&mut host, Key::Paste(NAME.into()));
        let retry = enter(&mut host);
        let replacement = b"!";
        host.report(Report::Read(root::Given::Whole { name: NAME.into(), bytes: replacement.as_slice().into() }));
        let prefix = format!("Not attached: {} — ", str::from_utf8(name).unwrap());
        assert!(frame.contains(&prefix) && frame.contains(reason), "{frame}");
        assert_eq!(failed_value.as_deref(), Some(name));
        assert_eq!(retry.read.as_deref(), Some(NAME));
        assert_eq!(path_box(&host), None);
        assert_eq!(attachments(&host), [(NAME, 1), (FILLER[0], SIZE), (FILLER[1], SIZE), (FILLER[2], SIZE)]);
        let ready = text(&mut host);
        assert!(
            ready.contains("a.txt · 1 byte") && ready.contains("Add a message or press Enter to send the files"),
            "{ready}"
        );
    }
}

#[test]
fn the_path_bound_keeps_a_literal_path_whole() {
    const BOUND: u32 = temper_client_tui::limits::FILE_PATH_BYTES;
    for (pasted, read) in [(BOUND, true), (BOUND + 1, false)] {
        let mut host = copy::composing_copy_host();
        typed(&mut host, SEND);
        enter(&mut host);
        let path = vec![b'x'; skein_lib::usize_of(pasted)];
        press(&mut host, Key::Paste(path.clone().into()));
        let duty = enter(&mut host);
        assert_eq!(duty.read.as_deref(), read.then_some(path.as_slice()));
    }
}

pub(super) fn start(duties: &Duties) -> Token {
    let writes = copy_start::forge_writes(duties);
    let [(exchange, w::Scope::Deployment, f::Request::SendFile(file))] = writes.as_slice() else {
        panic!("one file start: {writes:?}");
    };
    assert_eq!((file.task, file.name.as_ref(), file.size), (copy::CHAT, NAME, SIZE));
    assert!(sent_ask(duties).is_empty(), "no words before the file");
    *exchange
}

#[test]
fn undo_cannot_restore_words_into_an_in_flight_file_send() {
    let mut host = attached();
    host.frame();
    empty(&host.report(Report::Key(Key::Char('x'))));
    empty(&host.report(Report::Key(Key::Backspace)));
    assert_eq!(host.event_of(&Key::ControlUnderscore), Some(Event::Typed { value: b"x".as_slice().into() }));

    let exchange = start(&enter(&mut host));
    host.frame();
    assert_eq!(host.event_of(&Key::ControlUnderscore), None);
    empty(&host.report(Report::Key(Key::ControlUnderscore)));
    assert_eq!(host.words(), b"");

    let piece = acknowledge(&mut host, exchange, 0, false);
    let writes = copy_start::forge_writes(&piece);
    let [(exchange, _, f::Request::FilePiece(_))] = writes.as_slice() else { panic!("one file piece") };
    assert!(sent_ask(&acknowledge(&mut host, *exchange, SIZE, true)).is_empty(), "the file sends without words");
}

#[test]
fn enter_with_words_sends_them_after_the_file() {
    let mut host = attached();
    typed(&mut host, WORDS);
    let exchange = start(&enter(&mut host));
    assert!(text(&mut host).contains("Sending a.txt…"));
    let piece = acknowledge(&mut host, exchange, 0, false);
    assert!(sent_ask(&piece).is_empty(), "no words before the piece");
    let writes = copy_start::forge_writes(&piece);
    let [(exchange, w::Scope::Deployment, f::Request::FilePiece(piece))] = writes.as_slice() else {
        panic!("one file piece: {writes:?}");
    };
    assert_eq!((piece.task, piece.number, piece.offset, piece.bytes.as_ref()), (copy::CHAT, FILE, 0, CONTENTS));
    let after = acknowledge(&mut host, *exchange, SIZE, true);
    let asks = sent_ask(&after);
    let [(_, w::Ask::Message(message))] = asks.as_slice() else {
        panic!("the message after the file is admitted: {asks:?}");
    };
    assert_eq!((message.task, message.words.as_ref()), (copy::CHAT, WORDS));
}

#[test]
fn enter_sends_files_before_using_a_standing_reply() {
    const QUESTION_CHAT: u64 = 7; // waiting_at's task.
    let offer = copy::copy(&[]);
    let question = f::CopyAnswer { offer: None, ..copy::copy(&[]) };
    let mut offering = signed_host(true).0;
    copy::open_composing_copy(&mut offering, copy::CHAT, &offer);
    let asking = waiting_with_copy(true, Some(&question));
    let asking_with_words = waiting_with_copy(true, Some(&question));
    for (mut host, task, prompt, words) in [
        (Box::new(offering), copy::CHAT, "An offer · Enter accepts it", b"".as_slice()),
        (Box::new(asking), QUESTION_CHAT, "1. Comma", b""),
        (Box::new(asking_with_words), QUESTION_CHAT, "1. Comma", b"1"),
    ] {
        let standing = text(&mut host);
        press(&mut host, ALT_SLASH);
        enter(&mut host);
        press(&mut host, Key::Paste(NAME.into()));
        enter(&mut host);
        host.report(whole(NAME));
        typed(&mut host, words);
        let duties = enter(&mut host);
        let writes = copy_start::forge_writes(&duties);
        let [(_, _, f::Request::SendFile(file))] = writes.as_slice() else { panic!("one upload: {writes:?}") };
        assert!(standing.contains(prompt), "{standing}");
        assert_eq!((file.task, file.name.as_ref()), (task, NAME));
        assert_eq!(sent_ask(&duties), []);
    }
}

fn acknowledge(host: &mut Host, exchange: Token, received: u32, admitted: bool) -> Duties {
    let duties = file_sent(host, exchange, received, admitted);
    stored(host, duties)
}

pub(super) fn file_sent(host: &mut Host, exchange: Token, received: u32, admitted: bool) -> Duties {
    let answer = f::FileSent { task: copy::CHAT, number: FILE, received, admitted };
    copy_start::answer(host, exchange, f::Outcome::FileSent(answer))
}

#[test]
fn enter_while_the_path_is_reading_does_nothing() {
    let mut host = copy::composing_copy_host();
    read(&mut host);
    empty(&enter(&mut host));
    assert_eq!(path_box(&host), Some(PATH));
}

#[test]
fn an_abandoned_read_cannot_complete_a_new_prompt() {
    let mut host = copy::composing_copy_host();
    read(&mut host);
    press(&mut host, Key::Escape);
    let queued = read_path(&mut host, TWO_WORDS);
    let late = host.report(whole(NAME));
    let path_after_late = path_box(&host).map(Box::<[u8]>::from);
    let late_attachments = attachments(&host).len();
    let retry = enter(&mut host);
    assert!(queued.read.is_none());
    empty(&late);
    assert_eq!(path_after_late.as_deref(), Some(TWO_WORDS));
    assert_eq!(late_attachments, 0);
    assert_eq!(retry.read.as_deref(), Some(TWO_WORDS));
}

#[test]
fn a_delayed_read_stays_abandoned_across_copy_chats() {
    const OTHER_CHAT: u64 = 13;
    let answer = f::CopyAnswer { offer: None, ..copy::copy(&[]) };
    for path in [&[OTHER_CHAT][..], &[OTHER_CHAT, copy::CHAT][..]] {
        let mut host = copy::composing_copy_host();
        read(&mut host);
        for task in path {
            copy::open_composing_copy(&mut host, *task, &answer);
        }
        let new_path = read_path(&mut host, TWO_WORDS);
        let late = host.report(whole(NAME));
        assert!(new_path.read.is_none(), "one read is still outstanding");
        empty(&late);
        assert_eq!(path_box(&host), Some(TWO_WORDS));
        assert!(attachments(&host).is_empty(), "the completion belongs to neither visit");
    }
}

#[test]
fn empty_enter_without_attachments_sends_nothing() {
    empty(&enter(&mut copy::composing_copy_host()));
}

const SAVED_PATH: &[u8] = b"/data/a.txt";
const WRITE_ERROR: &[u8] = b"the write failed";
const OLDER: u64 = FILE - 1;
const NEWER: u64 = FILE + 1;

pub(super) fn handed(number: u64) -> f::HandedFileLine {
    f::HandedFileLine {
        number,
        name: NAME.into(),
        size: SIZE,
        sha256: skein_lib::sha256::digest(CONTENTS),
        run: 1,
        at: 0,
    }
}

fn choose_files(host: &mut Host) {
    typed(host, FILES);
    enter(host);
}

fn numbered_read(duties: &Duties, number: u64) -> ReplySlot {
    let reads = follow::forge_reads(duties);
    let [(slot, f::Read::HandedFile(file))] = reads.as_slice() else { panic!("one handed file read") };
    assert_eq!((file.task, file.number, file.from), (copy::CHAT, number, 0));
    *slot
}

fn deliver_file(host: &mut Host, slot: ReplySlot, result: f::HandedFileResult) -> Duties {
    let answer = f::HandedFileAnswer { result };
    let envelope = w::ReadAnswer::Value(w::Owned {
        owner: w::Owner::Family(w::Family { number: temper_client_protocol_wire::FORGE }),
        version: temper_client_protocol_wire::CLIENT_VERSION,
        record: answer.encode(&f::CEILINGS).expect("handed file answer"),
    });
    reply_slot(host, slot, envelope.encode(&w::CEILINGS).expect("read answer"))
}

fn piece(bytes: &[u8]) -> f::HandedFileResult {
    f::HandedFileResult::Piece(f::HandedFilePiece {
        name: NAME.into(),
        size: SIZE,
        sha256: skein_lib::sha256::digest(CONTENTS),
        from: 0,
        bytes: bytes.into(),
    })
}

fn downloading(directory: bool) -> (Host, ReplySlot) {
    let mut host = copy::composing_copy_with_files(&[handed(FILE)]);
    host.download_directory = directory;
    choose_files(&mut host);
    let slot = numbered_read(&enter(&mut host), FILE);
    (host, slot)
}

fn download_answer(directory: bool) -> (Host, Duties) {
    let (mut host, slot) = downloading(directory);
    let duties = deliver_file(&mut host, slot, piece(CONTENTS));
    (host, duties)
}

fn download_notice(host: &Host) -> Option<&root::pages::chat::files::DownloadNotice> {
    host.root.pages().chat().expect("copy chat").download_notice()
}

#[test]
fn a_slash_choice_opens_the_files_pane_when_empty() {
    let mut host = copy::composing_copy_host();
    key_words(&mut host, "/fil");
    let duties = enter(&mut host);
    let frame = text(&mut host);
    empty(&duties);
    assert!(frame.contains("Files from chat") && frame.contains("No files from this chat yet"), "{frame}");
    assert!(frame.contains("↑ ↓ select · Enter saves · Esc returns to chat"), "{frame}");
    empty(&enter(&mut host));
}

#[test]
fn unavailable_files_commands_never_go_as_words() {
    for open in [|| signed_host(true).0, waiting_host as fn() -> Host] {
        let mut host = open();
        typed(&mut host, b"/files extra");
        empty(&enter(&mut host));
        let frame = text(&mut host);
        assert!(frame.contains("/files is only available in a chat in its own copy"), "{frame}");
    }
}

#[test]
fn files_from_alt_slash_leaves_the_draft_in_place() {
    let mut host = file_menu_over_draft();
    press(&mut host, Key::Down);
    enter(&mut host);
    assert!(text(&mut host).contains("No files from this chat yet"));
    empty(&press(&mut host, Key::Escape));
    host.frame();
    assert_eq!((host.words(), host.focus.caret, host.focus.node), (WORDS, 1, host.view.box_node()));
}

fn selected_older() -> (Host, u64) {
    let (mut host, watch, _) = copy::composing_copy_with_watches(&[handed(FILE), handed(OLDER)]);
    choose_files(&mut host);
    press(&mut host, Key::Down);
    (host, watch)
}

#[test]
fn arrival_keeps_the_selected_number_with_equal_names() {
    let (mut host, watch) = selected_older();
    copy::copy_delivery(&mut host, watch, &copy::files_answer(&[handed(NEWER), handed(FILE), handed(OLDER)]));
    let frame = text(&mut host);
    assert!(frame.contains("❯ #2  a.txt · 5 bytes"), "{frame}");
    numbered_read(&enter(&mut host), OLDER);
}

#[test]
fn a_dropped_selection_requires_moving_before_enter_saves() {
    let (mut host, watch) = selected_older();
    copy::copy_delivery(&mut host, watch, &copy::files_answer(&[handed(FILE)]));
    let frame = text(&mut host);
    assert!(frame.contains("No longer kept"), "{frame}");
    empty(&enter(&mut host));
    press(&mut host, Key::Up);
    numbered_read(&enter(&mut host), FILE);
}

#[test]
fn repeat_enter_does_not_restart_a_download_or_write() {
    let (mut host, slot) = downloading(true);
    let reading = text(&mut host);
    empty(&enter(&mut host));
    deliver_file(&mut host, slot, piece(CONTENTS));
    let writing = text(&mut host);
    empty(&enter(&mut host));
    for frame in [reading, writing] {
        assert!(frame.contains("Saving a.txt…") && !frame.contains("Saved:") && !frame.contains("hello"), "{frame}");
    }
}

#[test]
fn dropped_or_corrupt_reads_never_ask_for_a_write() {
    for (result, why) in
        [(f::HandedFileResult::Dropped, "No longer kept"), (piece(b"other"), "file failed its SHA-256 check")]
    {
        let (mut host, slot) = downloading(true);
        let duties = deliver_file(&mut host, slot, result);
        assert!(duties.save.is_none());
        let frame = text(&mut host);
        assert!(frame.contains(&format!("Not saved: a.txt — {why}")), "{frame}");
    }
}

#[test]
fn a_checked_download_becomes_a_save_duty() {
    let (_, duties) = download_answer(true);
    assert_eq!(duties.save, Some(Save { task: copy::CHAT, number: FILE, name: NAME.into(), bytes: CONTENTS.into() }));
}

fn written(host: &mut Host, task: u64, number: u64, result: Result<&[u8], &[u8]>) {
    host.report(Report::Written { task, number, written: result.map(Into::into).map_err(Into::into) });
}

fn assert_saved_on_quiet_line(host: &mut Host) {
    let frame = text(host);
    let line = frame.lines().last().expect("quiet line");
    assert!(line.contains("● Live") && line.contains("Saved: /data/a.txt"), "{frame}");
    assert_eq!(frame.matches("Saved:").count(), 1, "{frame}");
    assert!(!frame.contains("Saving a.txt…"), "{frame}");
}

#[test]
fn a_saved_file_notice_expires_from_the_write_report() {
    const BEFORE_END: Duration = Duration::from_secs(5);
    const LIFETIME: Duration = Duration::from_secs(6);
    let (mut host, _) = download_answer(true);
    // The timer starts at write completion, not at the download or pane opening.
    let reported = host.env.now.saturating_add(LIFETIME);
    host.clocks(reported, Wall::from_nanos(reported.as_nanos()));
    written(&mut host, copy::CHAT, FILE, Ok(SAVED_PATH));
    assert_saved_on_quiet_line(&mut host);

    empty(&press(&mut host, Key::Escape));
    let before = reported.saturating_add(BEFORE_END);
    host.clocks(before, Wall::from_nanos(before.as_nanos()));
    host.report(Report::Due);
    assert_saved_on_quiet_line(&mut host);

    let end = reported.saturating_add(LIFETIME);
    host.clocks(end, Wall::from_nanos(end.as_nanos()));
    host.report(Report::Due);
    assert!(!text(&mut host).contains("Saved:"));
    choose_files(&mut host);
    let frame = text(&mut host);
    assert!(frame.contains("Files from chat") && !frame.contains("Saved:"), "{frame}");
}

#[test]
fn a_write_completed_after_escape_uses_the_chat_notice() {
    let (mut host, _) = download_answer(true);
    empty(&press(&mut host, Key::Escape));
    let pending = text(&mut host);
    assert!(!pending.contains("Files from chat") && pending.contains("Saving a.txt…"), "{pending}");
    written(&mut host, copy::CHAT, FILE, Ok(SAVED_PATH));
    assert_saved_on_quiet_line(&mut host);
}

#[test]
fn unrelated_write_reports_do_not_show_a_save_notice() {
    const OTHER_CHAT: u64 = copy::CHAT + 1;
    let (mut host, _) = download_answer(true);
    for (task, number) in [(OTHER_CHAT, FILE), (copy::CHAT, OLDER)] {
        written(&mut host, task, number, Ok(SAVED_PATH));
        assert_eq!(host.state().notice(), None);
        let frame = text(&mut host);
        assert!(frame.contains("Saving a.txt…") && !frame.contains("Saved:"), "{frame}");
    }
}

#[test]
fn a_failed_write_keeps_its_reason_in_the_chat() {
    use root::{Saved, pages::chat::files::DownloadNotice};
    let (mut host, _) = download_answer(true);
    empty(&press(&mut host, Key::Escape));
    written(&mut host, copy::CHAT, FILE, Err(WRITE_ERROR));
    assert_eq!(
        download_notice(&host),
        Some(&DownloadNotice::Saved { name: NAME.into(), saved: Saved::Failed { why: WRITE_ERROR.into() } })
    );
    assert_eq!(host.state().notice(), None);
    let frame = text(&mut host);
    assert!(frame.contains("Not saved: a.txt — the write failed") && !frame.contains("Saving a.txt…"), "{frame}");
}

#[test]
fn without_a_download_directory_the_host_fails_the_save() {
    use root::{Saved, pages::chat::files::DownloadNotice};
    let (host, duties) = download_answer(false);
    assert_eq!(duties.save, None);
    assert_eq!(
        download_notice(&host),
        Some(&DownloadNotice::Saved {
            name: NAME.into(),
            saved: Saved::Failed { why: b"no download directory is set".as_slice().into() },
        })
    );
}
