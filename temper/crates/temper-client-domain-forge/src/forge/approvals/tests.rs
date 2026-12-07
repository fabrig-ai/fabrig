use super::*;
use crate::tests::fixtures;

#[test]
fn a_session_keeps_delivered_follow_needs() {
    let limits = fixtures::limits().forge;
    let mut side = Side::new(&limits, fixtures::SEED);
    side.approvals_open = true;
    let title: Box<[u8]> = b"follow 2: org/source main \xe2\x86\x92 org/target release".as_slice().into();
    let words: Box<[u8]> = b"try again".as_slice().into();
    let document = w::Approvals {
        rows: List::with_capacity(0),
        more: 0,
        follows: List::from_boxed(Box::new([w::FollowNeed {
            project: fixtures::PROJECT,
            follow: 2,
            task: Some(19),
            title: title.clone(),
            after: [42; 32],
            change: Some(20),
            words: words.clone(),
            others: 1,
            since: 31,
            bound: 66,
        }])),
        stock: List::with_capacity(0),
        role_files: List::with_capacity(0),
    };
    let record = Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: wire::approvals(&document) };
    let event = rows(&record, limits).expect("approvals delivery");
    receive(&mut side, event, &mut Queue::uncapped());
    assert_eq!(
        side.approvals().follows(),
        &[FollowNeed {
            project: fixtures::PROJECT,
            follow: 2,
            task: Some(19),
            title,
            after: [42; 32],
            change: Some(20),
            words,
            others: 1,
            since: Wall::from_nanos(31),
            bound: Wall::from_nanos(66),
        }]
    );
}
