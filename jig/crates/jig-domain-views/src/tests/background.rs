use super::*;

const RUN: Token = Token::new(7);
const HOST: Token = Token::new(9);
const ATTEMPT: u64 = 10;
const FIRST: Wall = Wall::from_nanos(9);
const LATER: Wall = Wall::from_nanos(21);
const DESCRIPTION: &[u8] = b"Run the exit tests";

fn begin(domain: &mut Domain, attempt: u64, number: u64, description: Option<Box<[u8]>>, wall: Wall) {
    let mut out = Queue::uncapped();
    step(
        domain,
        &Env { now: Time::ZERO, wall, limits: LIMITS },
        Event::BackgroundBegun { run: RUN, attempt, host: HOST, number, description },
        &mut out,
    );
    assert!(out.is_empty(), "a background command is document state, not provisional text");
}

#[test]
fn background_commands_keep_start_order_and_engine_wall_up_to_sixteen() {
    let mut domain = Domain::new(&LIMITS);
    // Host numbers aren't a sort key; the view records arrival order.
    begin(&mut domain, ATTEMPT, 90, Some(Box::from(DESCRIPTION)), FIRST);
    for number in 1..16 {
        begin(&mut domain, ATTEMPT, number, None, LATER);
    }
    let expected = background(&domain, RUN, ATTEMPT);
    assert_eq!(expected.len(), 16);
    assert_eq!(expected.get(0), Some(&Background { description: Some(Box::from(DESCRIPTION)), began: FIRST }));
    assert_eq!(expected.last(), Some(&Background { description: None, began: LATER }));
    let mark = background_mark(&domain, RUN, ATTEMPT);
    begin(&mut domain, ATTEMPT, 16, Some(Box::from(b"past the cap".as_slice())), LATER);
    begin(&mut domain, ATTEMPT, 90, None, LATER);
    assert_eq!(background(&domain, RUN, ATTEMPT), expected);
    assert_eq!(background_mark(&domain, RUN, ATTEMPT), mark);
}

#[test]
fn a_command_end_removes_only_its_number_in_the_same_attempt() {
    let mut domain = Domain::new(&LIMITS);
    for (number, description) in [(7, b"first".as_slice()), (4, b"middle"), (2, b"last")] {
        begin(&mut domain, ATTEMPT, number, Some(Box::from(description)), FIRST);
    }
    let original = background(&domain, RUN, ATTEMPT);
    let mark = background_mark(&domain, RUN, ATTEMPT);
    for (attempt, number) in [(ATTEMPT - 1, 4), (ATTEMPT, 3)] {
        drive(&mut domain, Event::BackgroundEnded { run: RUN, attempt, host: HOST, number });
    }
    assert_eq!(background_mark(&domain, RUN, ATTEMPT), mark);
    assert_eq!(background(&domain, RUN, ATTEMPT), original);
    drive(&mut domain, Event::BackgroundEnded { run: RUN, attempt: ATTEMPT, host: HOST, number: 4 });
    assert_ne!(background_mark(&domain, RUN, ATTEMPT), mark);
    let rest = background(&domain, RUN, ATTEMPT);
    assert_eq!(rest.len(), 2);
    assert_eq!((rest.get(0), rest.get(1)), (original.get(0), original.get(2)));
}

#[test]
fn only_an_attempt_change_or_run_end_clears_background_through_the_text_slot() {
    let mut domain = Domain::new(&LIMITS);
    begin(&mut domain, ATTEMPT, 1, Some(Box::from(DESCRIPTION)), FIRST);
    let first = background(&domain, RUN, ATTEMPT);
    for (attempt, turn, retry) in [(ATTEMPT, 1, 0), (ATTEMPT, 1, 1), (ATTEMPT, 2, 0), (ATTEMPT + 1, 1, 0)] {
        drive(
            &mut domain,
            Event::Text {
                run: RUN,
                turn: TurnName { attempt, turn, retry },
                offset: 0,
                text: Box::new([]),
                call: None,
            },
        );
        if attempt == ATTEMPT {
            assert_eq!(background(&domain, RUN, attempt), first);
        } else {
            assert!(background(&domain, RUN, attempt).is_empty());
        }
    }
    begin(&mut domain, ATTEMPT, 2, None, LATER);
    assert!(background(&domain, RUN, ATTEMPT).is_empty());
    begin(&mut domain, ATTEMPT + 1, 1, None, LATER);
    assert_eq!(background(&domain, RUN, ATTEMPT + 1).len(), 1);
    drive(&mut domain, Event::RunEnded { run: RUN });
    assert!(background(&domain, RUN, ATTEMPT + 1).is_empty());
    assert_eq!(retained_attempt(&domain, RUN), None);
}
