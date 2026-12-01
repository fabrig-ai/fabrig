use super::*;

#[test]
fn a_follow_end_notice_owed_survives_storage() {
    let mut row = row();
    row.stopped = None;
    let mut ended = entry(d::FollowState::Ended(b"try again".as_slice().into()));
    ended.notice_owed = true;
    row.queue = Box::new([ended]);
    round_trip(row);
}

#[test]
fn earlier_follow_entries_do_not_owe_a_notice() {
    use skein_codec::{
        Record,
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::{Buffer, Reader};
    use temper_protocol_store_codec::{SCHEMA, v25};

    const ROOM: u32 = 1024;
    let (prefix, field) = SCHEMA.split_once(" notice_owed: bool").unwrap();
    let (_, rest) = field.split_once(" }").unwrap();
    let previous = skein_lib::bytes::concat(&[prefix.as_bytes(), b" }", rest.as_bytes()]);
    let old = schema::parse(&previous).unwrap();
    let new = schema::parse(SCHEMA.as_bytes()).unwrap();
    let old_root = old.root(b"FollowEntry", None).unwrap();
    let new_root = new.root(b"FollowEntry", None).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
    let mut ended = entry(d::FollowState::Ended(b"try again".as_slice().into()));
    ended.notice_owed = true;
    let mut wire = crate::generated::store::follow_entry_to_record(&ended).unwrap();
    let mut work = Workspace::new();
    let mut earlier = Buffer::with_capacity(ROOM);
    let mut current = Buffer::with_capacity(ROOM);
    assert!(work.fit(&write_old));
    write_old.convert(&wire.encode(&v25::CEILINGS).unwrap(), &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    wire.notice_owed = false;
    assert_eq!(v25::FollowEntry::decode(&v25::CEILINGS, &mut Reader::new(current.as_slice())), Ok(wire));
}
