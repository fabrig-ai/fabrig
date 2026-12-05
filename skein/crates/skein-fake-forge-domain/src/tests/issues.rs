//! Setup seeds ordinary issues without making forge calls.

use super::*;
use crate::api::IssueSeed;

const SEED_AUTHOR: u64 = STRANGER;
const TEXT: [(&[u8], &[u8]); 3] = [(b"third", b"first body"), (b"first", b""), (b"second", b"last body")];

pub(super) fn seed(h: &mut Harness, first: u64) {
    let mut issues = List::with_capacity(3);
    for (title, body) in TEXT {
        issues.push(IssueSeed { title: copy_of(title), body: copy_of(body) }).unwrap();
    }
    crate::seed_issues(&mut h.domain, &h.env.limits, REPOSITORY, first, SEED_AUTHOR, issues.into_boxed());
}

pub(super) fn seeded_page(page: u32, order: Order) -> Read {
    Read::Items {
        order,
        state: Some(State::Open),
        kind: Some(Kind::Issue),
        labels: names(&[]),
        author: Some(SEED_AUTHOR),
        since: Time::ZERO,
        page,
        limit: 0,
    }
}

#[test]
fn seeded_issues_are_read_as_ordinary_items() {
    let mut h = Harness::new(calm());
    seed(&mut h, 12);
    assert_eq!(h.call(PERSON, read(Read::Item { number: 11, after: 0, since: None })), Err(Error::Missing(What::Item)));
    for (number, (title, body)) in [12, 13, 14].into_iter().zip(TEXT) {
        let answer = h.ok(PERSON, read(Read::Item { number, after: 0, since: None }));
        let Answer::Item { item, comments, more } = answer else { panic!("expected item {number}") };
        assert_eq!(item.number, number);
        assert_eq!(item.author, SEED_AUTHOR);
        assert_eq!(item.kind, Kind::Issue);
        assert_eq!(item.state, State::Open);
        assert_eq!(item.title.as_ref(), title);
        assert_eq!(item.body.as_ref(), body);
        assert!(item.labels.is_empty());
        assert!(comments.is_empty());
        assert!(!more);
    }
    let pages: [(Order, u32, &[u64], bool); 4] = [
        (Order::LeastUpdated, 1, &[12, 13], true),
        (Order::LeastUpdated, 2, &[14], false),
        (Order::NewestCreated, 1, &[14, 13], true),
        (Order::NewestCreated, 2, &[12], false),
    ];
    for (order, page, expected, has_more) in pages {
        let Answer::Items { items, more, .. } = h.ok(PERSON, read(seeded_page(page, order))) else {
            panic!("expected page {page}")
        };
        assert_eq!(items.len(), expected.len());
        for (item, &number) in items.iter().zip(expected) {
            assert_eq!(item.number, number);
        }
        assert_eq!(more, has_more);
    }
}

#[test]
fn seeding_adds_no_permissions_or_notifications() {
    let mut h = Harness::new(calm());
    seed(&mut h, 12);
    assert_eq!(h.call(SEED_AUTHOR, read(Read::Item { number: 12, after: 0, since: None })), Err(Error::Forbidden));
    h.settle();
    assert!(h.heard().is_empty(), "the subscribed repository sends no hook for a seed");
    assert!(h.observations().is_empty(), "there were no writes");
}

#[test]
fn seeded_issues_count_against_capacity_and_share_numbering_with_pulls() {
    let mut config = calm();
    config.limits.items = 4;
    let mut h = Harness::new(config);
    seed(&mut h, 12);
    let work = b"work";
    let commit = h.commit(FIRST, &[(b"src", b"change")]);
    h.push(ENGINE, work, commit).unwrap();
    assert_eq!(h.open(work), Ok(Answer::Created(15)), "one slot remains after the seed");
    assert_eq!(h.call(PERSON, create(b"no room", b"", &[])), Err(Error::Full));
}
