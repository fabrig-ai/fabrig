//! People's own links (temper/docs/design/domain/forge/adoption-person.md, 2 and 3).
use super::*;
use crate::PersonLinkNote as Note;

const FORGE: u16 = 1;
const AT: u64 = 171;

fn row(forge: u16, person: u64, user: u64) -> Stored {
    Stored::PersonLink(PersonLink { forge, person, user, at: AT })
}

fn save(person: u64, user: u64) -> Request {
    Request::Save { record: row(FORGE, person, user), release: None, read_afresh: None }
}

fn note(person: u64, note: Note) -> Request {
    Request::PersonLinkNoted { forge: FORGE, person, note }
}

fn erase(forge: u16, person: u64) -> Request {
    Request::Erase { key: Key::PersonLink { forge, person } }
}

#[test]
fn a_person_link_takes_the_latest_evidence_unless_writer_full_or_ended() {
    let mut limits = LIMITS;
    limits.bindings = 2;
    let mut d = domain_with_limits(&limits);
    outputs(&mut d, Event::Restore { record: Stored::Forge(records::record(FORGE)) });
    d.writers.insert(FORGE, 17).expect("retained writer");
    let new = Linking::Linked { was: None, from: None };
    let mut out = Queue::uncapped();
    for (person, user, result, requests, held) in [
        (4, 7, new, &[save(4, 7), note(4, Note::Linked { user: 7 })][..], [Some(4), None, None]),
        (4, 7, Linking::Same, &[], [Some(4), None, None]),
        (
            5,
            7,
            Linking::Linked { was: None, from: Some(4) },
            &[erase(FORGE, 4), save(5, 7), note(5, Note::Taken { from: 4, user: 7 })],
            [Some(5), None, None],
        ),
        (
            5,
            8,
            Linking::Linked { was: Some(7), from: None },
            &[save(5, 8), note(5, Note::Replaced { was: 7, user: 8 })],
            [None, Some(5), None],
        ),
        (5, 17, Linking::Writer, &[note(5, Note::Writer { user: 17 })], [None, Some(5), None]),
        (6, 9, new, &[save(6, 9), note(6, Note::Linked { user: 9 })], [None, Some(5), Some(6)]),
        (4, 7, Linking::Full, &[note(4, Note::Full { user: 7 })], [None, Some(5), Some(6)]),
        // Taking a user at capacity doesn't grow the table.
        (
            4,
            9,
            Linking::Linked { was: None, from: Some(6) },
            &[erase(FORGE, 6), save(4, 9), note(4, Note::Taken { from: 6, user: 9 })],
            [None, Some(5), Some(4)],
        ),
        (
            5,
            9,
            Linking::Linked { was: Some(8), from: Some(4) },
            &[
                erase(FORGE, 4),
                save(5, 9),
                note(5, Note::Replaced { was: 8, user: 9 }),
                note(5, Note::Taken { from: 4, user: 9 }),
            ],
            [None, None, Some(5)],
        ),
    ] {
        assert_eq!(crate::link::person_link(&mut d, FORGE, person, user, AT, &mut out), result);
        for request in requests {
            assert_eq!(out.pop().as_ref(), Some(request));
        }
        assert!(out.is_empty());
        for (user, person) in [7, 8, 9].into_iter().zip(held) {
            assert_eq!(d.linked_person(FORGE, user), person);
        }
        for person in [4, 5, 6] {
            let mut linked = None;
            for (user, expected) in [7, 8, 9].into_iter().zip(held) {
                if expected == Some(person) {
                    linked = Some(user);
                }
            }
            assert_eq!(d.linked_user(FORGE, person), linked);
        }
    }
    forges_ended(&mut d, &mut out);
}

fn forges_ended(d: &mut Domain, out: &mut Queue<Request>) {
    let mut ended = records::record(2);
    ended.state = ForgeState::Ended { secrets_erased: false, box_removed: true };
    outputs(d, Event::Restore { record: Stored::Forge(ended) });
    for forge in [2, 3] {
        assert_eq!(crate::link::person_link(d, forge, 5, 9, AT, out), Linking::Ended);
        assert!(out.is_empty());
    }
}

#[test]
fn a_removed_forge_erases_its_restored_person_links_in_the_same_decision() {
    let mut d = setup_domain(&[], false);
    // Restore accepts either row order. The other forge uses the same party and user numbers.
    for record in
        [row(1, 4, 7), Stored::Forge(records::record(2)), row(1, 5, 8), row(2, 4, 7), Stored::Forge(records::record(1))]
    {
        assert!(outputs(&mut d, Event::Restore { record }).is_empty());
    }
    for (forge, person, user) in [(1, 4, 7), (1, 5, 8), (2, 4, 7)] {
        assert_eq!(d.linked_user(forge, person), Some(user));
        assert_eq!(d.linked_person(forge, user), Some(person));
    }
    let mut out = Queue::uncapped();
    assert!(crate::removal::begin(&mut d, FORGE, &mut out));
    let mut erased = skein_lib::List::with_capacity(2);
    while let Some(request) = out.pop() {
        if let Request::Erase { key: Key::PersonLink { forge, person } } = request {
            erased.push((forge, person)).expect("the two links on the removed forge");
        }
    }
    assert_eq!(erased.as_slice(), &[(1, 4), (1, 5)]);
    assert_eq!(d.linked_person(1, 7), None);
    assert_eq!(d.linked_user(1, 5), None);
    assert_eq!(d.linked_person(2, 7), Some(4));
    assert_eq!(d.linked_user(2, 4), Some(7));
}

#[test]
fn the_box_shadows_person_links_in_either_direction_until_its_link_clears() {
    let mut record = records::record(FORGE);
    record.person = Some(Link { person: 4, user: 7 });
    for under_box in [true, false] {
        let mut d = setup_domain(&[], under_box);
        for record in [Stored::Forge(record.clone()), row(FORGE, 4, 8), row(FORGE, 5, 7), row(FORGE, 6, 9)] {
            outputs(&mut d, Event::Restore { record });
        }
        assert_eq!(d.linked_person(FORGE, 7), Some(4));
        assert_eq!(d.linked_user(FORGE, 4), Some(7));
        assert_eq!(d.linked_person(FORGE, 8), None);
        assert_eq!(d.linked_user(FORGE, 5), None);
        assert_eq!(d.linked_person(FORGE, 9), Some(6));
        outputs(&mut d, Event::Owner { party: Some(4) });
        assert_eq!(d.link(FORGE), if under_box { record.person } else { None });
        for (person, user) in [(4, 8), (5, 7)] {
            if !under_box {
                assert_eq!(d.linked_person(FORGE, user), Some(person));
                assert_eq!(d.linked_user(FORGE, person), Some(user));
            }
        }
    }
}
