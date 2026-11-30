use jig_client::contract as c;
use jig_client_protocol_link::translate::{asks, reads};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_client_protocol_world::fixtures;
use skein_lib::{List, Reader, Wall};

#[test]
fn held_words_needs_document_counts_and_seen_round_trip() {
    const TASK: u64 = 7;
    const MESSAGE: u64 = u64::MAX;
    const ADDRESSED: u64 = 43;
    const AT: u64 = 55;
    const TEXT: &[u8] = b"the result is ready";
    let limits = fixtures::link_limits();
    let wire = &w::CEILINGS;
    let doc = w::Words {
        task: TASK,
        message: MESSAGE,
        addressed: ADDRESSED,
        at: AT,
        from: w::Requester::Task(w::RequesterTask { value: 11 }),
        words: w::DocumentText { bytes: TEXT.into(), cut: true },
    };
    let object = w::InboxObject::Words(w::InboxObjectWords { message: MESSAGE });
    let entry = w::InboxEntry {
        reply: None,
        task: w::TaskLink::Stored(w::TaskLinkStored { number: TASK, status: None }),
        project: Some(1),
        object: object.clone(),
        activity: None,
        at: Some(AT),
        unread: None,
        cursor: w::InboxCursor::Inbox(w::InboxCursorInbox { task: TASK, at: Some(AT), object }),
        projects: List::with_capacity(0),
        bound: None,
        card: Some(w::Card::Words(Box::new(doc.clone()))),
        parts: List::with_capacity(0),
    };
    let bytes = entry.encode(wire).expect("wire inbox entry");
    assert_eq!(w::InboxEntry::decode(wire, &mut Reader::new(&bytes)).expect("decoded entry"), entry);
    let bytes = w::ReadValue::Words(doc).encode(wire).expect("wire words document");
    let c::ReadValue::Words(value) = reads::value(&bytes, &limits).expect("client words document") else {
        panic!("words")
    };
    assert_eq!(
        (value.task, value.message, value.addressed, value.from, value.at),
        (TASK, MESSAGE, ADDRESSED, c::Requester::Task(11), Wall::from_nanos(AT))
    );
    assert_eq!(value.words.bytes(), TEXT);
    assert!(value.words.cut);
    let read = reads::read(&c::Read::Words { task: TASK, message: MESSAGE });
    assert_eq!(read, w::Read::Words(w::ReadWords { task: TASK, message: MESSAGE }));
    let mut me = jig_client_test_records::frame_record();
    me.needs.words = 2;
    let bytes = w::ReadValue::Me(me).encode(wire).expect("wire me");
    let c::ReadValue::Me(me) = reads::value(&bytes, &limits).expect("client me") else { panic!("me") };
    assert_eq!(me.needs.words, 2);
    let ask = asks::ask(&c::Ask::Seen { through: c::SeenThrough::Words { task: TASK, through: MESSAGE } }, wire)
        .expect("wire seen");
    let bytes = ask.encode(wire).expect("encoded seen");
    assert_eq!(
        w::Ask::decode(wire, &mut Reader::new(&bytes)).expect("decoded seen"),
        w::Ask::Seen(w::Seen { through: w::SeenThrough::Words(w::SeenWords { task: TASK, through: MESSAGE }) })
    );
}
