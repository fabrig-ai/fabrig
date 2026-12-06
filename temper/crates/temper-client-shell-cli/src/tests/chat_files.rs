use super::fixtures::{Frame, chat_files as f};
use skein_io::kernel::Exit;

#[test]
fn a_later_nonregular_attachment_prevents_sending_anything() {
    let mut frame = Frame::read(&[
        "task",
        "message",
        "41",
        "Take these",
        "--file",
        "one/link-file",
        "--file",
        "two/directory",
        "--key",
        "attach",
    ]);
    frame.link = b"a regular file";
    frame.drain();
    assert!(frame.opened(b"link-file"), "first input loaded before checking the second");
    assert_eq!(frame.requests(), 0, "no engine request including the words");
    assert_eq!(frame.exit(), Some(Exit::Code(1)));
    assert_eq!(frame.stderr(), b"temper ctl: two/directory: not a readable regular file\n");
}

#[test]
fn an_attachment_names_both_sides_of_the_local_bound() {
    const BOUND: usize = 1_048_576; // chat_files::UPLOAD_BYTES
    const OVER: &[u8] = &[b'f'; BOUND + 1];
    for (bytes, why) in [
        (&OVER[..BOUND], b"temper ctl: DIRECTORY does not exist\n".as_slice()),
        (OVER, b"temper ctl: one/link-file: local file bound is 1048576 bytes\n".as_slice()),
    ] {
        let mut frame = Frame::read(&["task", "message", "41", "--file", "one/link-file", "--key", "attach"]);
        frame.link = bytes;
        frame.absent = true;
        frame.drain();
        assert_eq!((frame.exit(), frame.stderr()), (Some(Exit::Code(1)), why));
    }
}

#[test]
fn a_download_publishes_a_sibling_temporary_then_confirms() {
    let mut frame = f::frame(f::Target::Free);
    frame.sign_in_then_deliver_me();
    assert_eq!(frame.stored(f::DESTINATION), Some(f::CONTENTS));
    assert!(frame.download.as_ref().expect("download").renamed.is_some(), "published by rename");
    assert_eq!(
        (frame.exit(), frame.stdout()),
        (Some(Exit::Code(0)), b"wrote received.bin: handed.bin, 3 bytes\n".as_slice())
    );
}

#[test]
fn an_existing_download_path_is_refused_before_the_read() {
    let mut frame = f::frame(f::Target::Exists);
    frame.drain();
    assert_eq!(frame.read_requests(), 0);
    assert_eq!(frame.stdout(), b"");
    assert_eq!(frame.exit(), Some(Exit::Code(1)));
    assert_eq!(frame.stderr(), b"temper ctl: received.bin exists\n");
}

#[test]
fn a_racing_download_path_leaves_no_temporary_or_confirmation() {
    let mut frame = f::frame(f::Target::Raced);
    frame.sign_in_then_deliver_me();
    let download = frame.download.as_ref().expect("download");
    assert_eq!(download.removed.as_ref(), Some(download.renamed.as_ref().expect("rename raced")));
    assert_eq!((frame.exit(), frame.stdout()), (Some(Exit::Code(1)), b"".as_slice()));
    assert_eq!(frame.stderr(), b"temper ctl: received.bin exists\n");
}

#[test]
fn a_binary_download_spans_stdout_writes_without_changing_bytes() {
    let mut frame = f::stdout_frame();
    frame.sign_in_then_deliver_me();
    assert_eq!((frame.exit(), frame.stdout()), (Some(Exit::Code(0)), f::STDOUT_CONTENTS));
}
