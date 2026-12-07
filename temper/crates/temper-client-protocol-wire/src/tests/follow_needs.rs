//! The approvals document's owner asks (temper/docs/design/client/forge/records.md, 12).
use super::*;

fn document() -> v1::Approvals {
    v1::Approvals {
        rows: List::with_capacity(0),
        more: 0,
        follows: List::from_boxed(Box::new([v1::FollowNeed {
            project: 7,
            follow: 2,
            task: Some(19),
            title: b"Source into target".as_slice().into(),
            after: [42; 32],
            change: Some(20),
            words: b"cancelled by the operator".as_slice().into(),
            others: 1,
            since: 31,
            bound: 66,
        }])),
        stock: List::with_capacity(0),
        role_files: List::with_capacity(0),
    }
}

#[test]
fn approvals_round_trip_follow_needs() {
    let document = document();
    assert_eq!(crate::decode_approvals(&crate::approvals(&document), &v1::CEILINGS), Some(document));
}

#[test]
fn earlier_approvals_default_to_no_follow_needs() {
    use skein_codec::{
        layout::{Mode, Plan, Workspace},
        schema,
    };
    use skein_lib::Buffer;

    const ROOM: u32 = 1024;
    let source = crate::CLIENT_SCHEMA;
    let (prefix, field) = source.split_once(" follows: list 8 FollowNeed").unwrap();
    let (_, rest) = field.split_once(" }").unwrap();
    let previous = skein_lib::bytes::concat(&[prefix.as_bytes(), b" }", rest.as_bytes()]);
    let old = schema::parse(&previous).unwrap();
    let new = schema::parse(source.as_bytes()).unwrap();
    let old_root = old.root(b"Approvals", None).unwrap();
    let new_root = new.root(b"Approvals", None).unwrap();
    let write_old = Plan::between(Mode::Read, &new, new_root, &[], &old, old_root, &[]).unwrap();
    let read_old = Plan::derive(&old, old_root, &[], &new, new_root, &[]).unwrap();
    let mut document = document();
    let mut work = Workspace::new();
    let mut earlier = Buffer::with_capacity(ROOM);
    let mut current = Buffer::with_capacity(ROOM);
    assert!(work.fit(&write_old));
    write_old.convert(&crate::approvals(&document), &mut earlier, &mut work).unwrap();
    assert!(work.fit(&read_old));
    read_old.convert(earlier.as_slice(), &mut current, &mut work).unwrap();
    document.follows = List::with_capacity(0);
    assert_eq!(crate::decode_approvals(current.as_slice(), &v1::CEILINGS), Some(document));
}
