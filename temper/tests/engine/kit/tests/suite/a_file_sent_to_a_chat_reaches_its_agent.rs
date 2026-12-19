//! A person sends a file to a chat: the page shows it arriving and waiting, the chat's agent is woken, told and
//! shown the file in its workspace, and once it has read it, the page shows the file as sent with the run that got it.
//!
//! Carries the engine's half of the world's `forge_routes::work::copies::sent_files`
//! `a_whole_upload_keeps_three_pieces_and_wakes_the_chat`, `a_live_tell_settles_and_records_only_its_assigned_files`
//! and `the_copy_watch_puts_unsent_rows_before_the_sent_record`. What each answer to a start or a piece says, and
//! what the engine keeps for it, are the unit tests of `temper-engine-domain-forge`'s `domain/sent_files/tests.rs`.
use temper_engine_kit::{Act, Ask, CHAT, ChatFile, FILE_PIECE, FileState, Sending, Who, deploy};

#[test]
fn a_file_sent_to_a_chat_reaches_its_agent() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 1);
    d.next(Who::Task(chat), Act::Receive);

    // Three pieces, the last partial.
    let shot = [vec![0x11; FILE_PIECE], vec![0x22; FILE_PIECE], vec![0x33; 150_000 - 2 * FILE_PIECE]].concat();
    let file = |state| ChatFile { number: 1, name: "shot.png".into(), size: 150_000, state };
    assert_eq!(d.start_sending(chat, "shot.png", &shot), Sending::Sent { number: 1, received: 0, whole: false });
    assert_eq!(d.chat_files(chat), [file(FileState::Incoming(0))], "the page shows the file starting");
    let first = u32::try_from(FILE_PIECE).expect("a piece fits");
    assert_eq!(
        d.send_piece(chat, 1, 0, &shot[..FILE_PIECE]),
        Sending::Sent { number: 1, received: first, whole: false }
    );
    assert_eq!(d.chat_files(chat), [file(FileState::Incoming(first))], "and arriving");
    d.send_piece(chat, 1, FILE_PIECE, &shot[FILE_PIECE..2 * FILE_PIECE]);
    let last = d.send_piece(chat, 1, 2 * FILE_PIECE, &shot[2 * FILE_PIECE..]);
    assert_eq!(last, Sending::Sent { number: 1, received: 150_000, whole: true });
    assert_eq!(d.chat_files(chat), [file(FileState::Waiting)], "the page shows the whole file waiting");
    assert_eq!(d.runs(chat), 1, "the agent has not run yet");

    d.run_until_quiet();
    assert_eq!(d.runs(chat), 2, "the file woke the chat's agent");
    let [got] = d.files_received(chat).try_into().expect("one run received files");
    assert_eq!(
        got.told,
        ["You hold sent file 1: Your person sent shot.png, 150000 bytes: it is received/shot.png."],
        "the agent was told what arrived, and where"
    );
    assert_eq!(got.directory, "received");
    assert_eq!(got.to_hand, ("to-hand".to_owned(), 1_048_576, 4, 4_194_304), "and what it may hand back");
    assert_eq!(got.files, [("shot.png".to_owned(), shot)], "it read the file whole");
    assert_eq!(d.chat_files(chat), [file(FileState::Sent(got.run))], "the page shows the file sent with that run");

    // The next file comes first on the page, still arriving, above the one already sent.
    assert_eq!(d.start_sending(chat, "notes.txt", b"small"), Sending::Sent { number: 2, received: 0, whole: false });
    let notes = ChatFile { number: 2, name: "notes.txt".into(), size: 5, state: FileState::Incoming(0) };
    assert_eq!(d.chat_files(chat), [notes.clone(), file(FileState::Sent(got.run))]);
    assert_eq!(d.send_piece(chat, 2, 0, b"small"), Sending::Sent { number: 2, received: 5, whole: true });
    assert_eq!(d.chat_files(chat), [ChatFile { state: FileState::Waiting, ..notes }, file(FileState::Sent(got.run))]);
}
