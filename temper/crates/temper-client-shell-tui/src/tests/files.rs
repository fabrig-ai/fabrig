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

fn enter(host: &mut Host) -> Duties {
    host.frame();
    let duties = host.report(Report::Key(Key::Enter));
    stored(host, duties)
}

fn read(host: &mut Host) -> Duties {
    typed(host, b"/send /data/a.txt");
    enter(host)
}

pub(super) fn attached() -> Host {
    attached_with_task().0
}

pub(super) fn attached_with_task() -> (Host, u64) {
    let (mut host, task_watch) = copy::composing_copy_with_task(&[]);
    read(&mut host);
    host.report(Report::Read(root::Given::Whole { name: NAME.into(), bytes: CONTENTS.into() }));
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
fn a_whole_read_attaches_its_name_and_size() {
    let host = attached();
    let chat = host.root.pages().chat().expect("copy chat");
    let [file] = chat.attachments() else { panic!("one attached file") };
    assert_eq!((file.name(), file.size()), (NAME, SIZE));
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

fn acknowledge(host: &mut Host, exchange: Token, received: u32, admitted: bool) -> Duties {
    let duties = file_sent(host, exchange, received, admitted);
    stored(host, duties)
}

pub(super) fn file_sent(host: &mut Host, exchange: Token, received: u32, admitted: bool) -> Duties {
    let answer = f::FileSent { task: copy::CHAT, number: FILE, received, admitted };
    copy_start::answer(host, exchange, f::Outcome::FileSent(answer))
}

#[test]
fn a_second_send_path_while_reading_does_nothing() {
    let mut host = copy::composing_copy_host();
    read(&mut host);
    typed(&mut host, b"/send x");
    empty(&enter(&mut host));
    assert_eq!(host.words(), b"");
}

#[test]
fn empty_enter_without_attachments_sends_nothing() {
    empty(&enter(&mut copy::composing_copy_host()));
}

const SAVED_PATH: &[u8] = b"/data/a.txt";
const WRITE_ERROR: &[u8] = b"the write failed";

fn download_answer(directory: bool) -> (Host, Duties) {
    let sha256 = skein_lib::sha256::digest(CONTENTS);
    let file = f::HandedFileLine { number: FILE, name: NAME.into(), size: SIZE, sha256, run: 1, at: 0 };
    let mut host = copy::composing_copy_with_files(&[file]);
    host.download_directory = directory;
    host.act(Act::Download { number: FILE });
    let duties = host.report(Report::Due);
    let reads = follow::forge_reads(&duties);
    let [(slot, f::Read::HandedFile(_))] = reads.as_slice() else { panic!("one handed file read") };
    let answer = f::HandedFileAnswer {
        result: f::HandedFileResult::Piece(f::HandedFilePiece {
            name: NAME.into(),
            size: SIZE,
            sha256,
            from: 0,
            bytes: CONTENTS.into(),
        }),
    };
    let envelope = w::ReadAnswer::Value(w::Owned {
        owner: w::Owner::Family(w::Family { number: temper_client_protocol_wire::FORGE }),
        version: temper_client_protocol_wire::CLIENT_VERSION,
        record: answer.encode(&f::CEILINGS).expect("handed file answer"),
    });
    let duties = reply_slot(&mut host, *slot, envelope.encode(&w::CEILINGS).expect("read answer"));
    (host, duties)
}

fn download_notice(host: &Host) -> Option<&root::pages::chat::files::DownloadNotice> {
    host.root.pages().chat().expect("copy chat").download_notice()
}

#[test]
fn a_checked_download_becomes_a_save_duty() {
    let (_, duties) = download_answer(true);
    assert_eq!(duties.save, Some(Save { task: copy::CHAT, number: FILE, name: NAME.into(), bytes: CONTENTS.into() }));
}

#[test]
fn written_reports_reach_the_chat_as_saved_notices() {
    use root::{Saved, pages::chat::files::DownloadNotice};
    for (written, saved) in [
        (Ok(SAVED_PATH.into()), Saved::Written { path: SAVED_PATH.into() }),
        (Err(WRITE_ERROR.into()), Saved::Failed { why: WRITE_ERROR.into() }),
    ] {
        let (mut host, _) = download_answer(true);
        host.report(Report::Written { task: copy::CHAT, number: FILE, written });
        assert_eq!(download_notice(&host), Some(&DownloadNotice::Saved { name: NAME.into(), saved }));
    }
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
