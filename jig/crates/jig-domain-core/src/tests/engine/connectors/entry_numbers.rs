use super::*;
use effects::EntryNumbers;

fn say(engine: &mut Engine, env: &Env<Limits>, up: EntryNumbers) -> Queue<Request> {
    let input = Event::Connector(DECLARER, Up::Effects(effects::Up::EntryNumbers(up)));
    assert_eq!(engine::class(&input), Class::Taken);
    let mut out = Queue::uncapped();
    engine::step(engine, env, input, &mut out);
    out
}

fn numbered(mut out: Queue<Request>, request: Token) -> Option<u64> {
    let Some(Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::EntryNumbered { request: answered, entry }))) =
        out.pop()
    else {
        panic!("numbering replies in the requesting step");
    };
    assert_eq!(answered, request);
    assert!(out.is_empty());
    entry
}

fn reserve(engine: &mut Engine, env: &Env<Limits>, token: u64) -> Option<u64> {
    let request = Token::new(token);
    numbered(say(engine, env, EntryNumbers::Reserve { request }), request)
}

fn ceiling(engine: &mut Engine, env: &Env<Limits>) -> Option<u64> {
    let mut out = say(engine, env, EntryNumbers::Review);
    match out.pop() {
        Some(Request::Ask(DECLARER, contract::Ask::Effects(effects::Ask::EntryCandidateCeiling { through }))) => {
            assert!(out.is_empty());
            Some(through)
        }
        None => None,
        other => panic!("review can give only the reserved ceiling: {other:?}"),
    }
}

fn seal(engine: &mut Engine) -> Option<u64> {
    let mut out = Queue::uncapped();
    engine::seal(engine, false, &mut out);
    match out.pop() {
        Some(Request::Write(Write::Save(crate::Record::Core(crate::CoreRecord::Deployment(header))))) => {
            assert!(out.is_empty());
            Some(header.connector_rows)
        }
        None => None,
        other => panic!("only the deployment header can be sealed here: {other:?}"),
    }
}

fn started() -> (Engine, Env<Limits>) {
    let (_, mut engine, env) = port_twins();
    assert_eq!(seal(&mut engine), Some(0), "seal the bootstrap header before testing entry numbers");
    (engine, env)
}

#[test]
fn keeping_an_entry_advances_the_header() {
    let (mut engine, env) = started();
    let entry = reserve(&mut engine, &env, 41).unwrap();
    assert_eq!(entry, 1);
    assert!(say(&mut engine, &env, EntryNumbers::Kept { entry }).is_empty());
    assert_eq!(seal(&mut engine), Some(entry));

    assert!(say(&mut engine, &env, EntryNumbers::Kept { entry }).is_empty());
    assert_eq!(seal(&mut engine), None, "keeping an allocated entry again does not dirty the header");
}

#[test]
fn unused_candidates_leave_the_header_clean_and_retain_only_the_held_prefix() {
    let (mut engine, env) = started();
    assert_eq!(ceiling(&mut engine, &env), None);
    let held = reserve(&mut engine, &env, 41).unwrap();
    let unused = reserve(&mut engine, &env, 42).unwrap();
    assert_eq!((held, unused), (1, 2));
    assert_eq!(seal(&mut engine), None, "a reservation alone writes no header");
    assert_eq!(ceiling(&mut engine, &env), Some(unused));

    assert!(say(&mut engine, &env, EntryNumbers::Held { last: held }).is_empty());
    assert_eq!(seal(&mut engine), None, "retaining a candidate writes no header");
    assert_eq!(ceiling(&mut engine, &env), Some(held));
    assert_eq!(reserve(&mut engine, &env, 43), Some(unused));

    assert!(say(&mut engine, &env, EntryNumbers::Held { last: 0 }).is_empty());
    assert_eq!(seal(&mut engine), None, "dropping every candidate writes no header");
    assert_eq!(ceiling(&mut engine, &env), None);
    assert_eq!(reserve(&mut engine, &env, 44), Some(held));
}

#[test]
fn taking_a_number_skips_candidates_and_advances_the_header_without_a_keep() {
    let (mut engine, env) = started();
    assert_eq!(reserve(&mut engine, &env, 41), Some(1));
    let request = Token::new(42);
    let entry = numbered(say(&mut engine, &env, EntryNumbers::Take { request }), request);
    assert_eq!(entry, Some(2));
    assert_eq!(seal(&mut engine), entry);
    assert_eq!(ceiling(&mut engine, &env), None, "the allocated number covers earlier candidates");
    assert!(say(&mut engine, &env, EntryNumbers::Held { last: 0 }).is_empty());
    assert_eq!(reserve(&mut engine, &env, 43), Some(3));
}
