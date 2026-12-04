use super::{Harness, Line, List, Record, Rows, Scope, Token, rows};
use crate::{Erased, Event, Key, Range, Refusal, Request};

const CALLER: Token = Token::new(71);
const OTHER: Token = Token::new(72);
const CHARTER: u32 = 12;
const A: Scope = Scope::Goal { project: 7, goal: 9 };
const B: Scope = Scope::Goal { project: 7, goal: 10 };

fn lines(values: &[(Scope, u64)]) -> Rows {
    let mut records = List::with_capacity(super::LIMITS.load_rows);
    for (scope, name) in values {
        let line = Line { scope: scope.clone(), name: *name, revision: 1, description: b"note".as_slice().into() };
        records.push(Record::Line(line)).expect("the test page fits");
    }
    Rows { records }
}

fn select(h: &mut Harness, owner: Token, scopes: &[Scope]) -> Box<[Request]> {
    h.step(Event::CharterMatched { owner, scopes: List::from_boxed(scopes.into()) })
}

#[test]
fn a_charter_walk_erases_only_selected_goal_lines_and_entries_and_counts_split_scopes_once() {
    let mut h = Harness::new();
    let first = h.step(Event::EraseCharter { owner: CALLER, charter: CHARTER });
    let [Request::Load { owner, range: Range::Goals { after: None } }] = &*first else {
        panic!("first goal page: {first:?}");
    };
    assert_eq!(
        &*h.step(Event::Loaded { owner: *owner, rows: lines(&[(A, 10)]), more: true }),
        &[Request::CheckCharter { owner: *owner, charter: CHARTER, scopes: List::from_boxed(Box::new([A])) }]
    );
    assert_eq!(
        &*h.step(Event::DropProject { owner: OTHER, project: 7 }),
        &[Request::Refused { owner: OTHER, why: Refusal::Busy }]
    );
    let next = select(&mut h, *owner, &[A]);
    let first_line = Key::Line { scope: A, name: 10 };
    let [
        Request::Erase { key: Key::Entry { name: 10 } },
        Request::Erase { key },
        Request::Load { owner, range: Range::Goals { after } },
    ] = &*next
    else {
        panic!("erasure and continuation: {next:?}");
    };
    assert_eq!(key, &first_line);
    assert_eq!(after.as_ref(), Some(&first_line));
    assert_eq!(
        &*h.step(Event::Loaded { owner: *owner, rows: lines(&[(A, 11), (B, 12)]), more: false }),
        &[Request::CheckCharter { owner: *owner, charter: CHARTER, scopes: List::from_boxed(Box::new([A, B])) }]
    );
    let next = select(&mut h, *owner, &[A]);
    let [
        Request::Erase { key: Key::Entry { name: 11 } },
        Request::Erase { key },
        Request::Load { owner, range: Range::Goals { after } },
    ] = &*next
    else {
        panic!("only A's note is erased: {next:?}");
    };
    assert_eq!(*key, Key::Line { scope: A, name: 11 });
    assert_eq!(*after, Some(Key::Line { scope: B, name: 12 }), "advance past the unselected last line");
    assert_eq!(
        &*h.step(Event::Loaded { owner: *owner, rows: rows(&[]), more: false }),
        &[Request::CharterFinished { owner: CALLER, erased: Erased { scopes: 1, notes: 2 }, result: Ok(()) }]
    );
    assert!(!h.domain.busy());
}
