//! Giving and sending a chat's files (temper/docs/design/client/tui/host.md, 1).
use super::{copy, copy_start, *};
use root::pages::chat::files::{AttachmentNotice, FILE_BYTES};
use skein_lib::Token;
use temper_client_protocol_wire::v1 as f;

const PATH: &[u8] = b"/data/a.txt";
const NAME: &[u8] = b"a.txt";
const CONTENTS: &[u8] = b"hello";
const SIZE: u32 = 5; // CONTENTS' five bytes.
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

fn attached() -> Host {
    let mut host = copy::composing_copy_host();
    read(&mut host);
    host.report(Report::Read(root::Given::Whole { name: NAME.into(), bytes: CONTENTS.into() }));
    host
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

fn start(duties: &Duties) -> Token {
    let writes = copy_start::forge_writes(duties);
    let [(exchange, w::Scope::Deployment, f::Request::SendFile(file))] = writes.as_slice() else {
        panic!("one file start: {writes:?}");
    };
    assert_eq!((file.task, file.name.as_ref(), file.size), (copy::CHAT, NAME, SIZE));
    assert!(sent_ask(duties).is_empty(), "no words before the file");
    *exchange
}

#[test]
fn enter_without_words_starts_the_attached_file() {
    start(&enter(&mut attached()));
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
    let answer = f::FileSent { task: copy::CHAT, number: FILE, received, admitted };
    let duties = copy_start::answer(host, exchange, f::Outcome::FileSent(answer));
    stored(host, duties)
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
