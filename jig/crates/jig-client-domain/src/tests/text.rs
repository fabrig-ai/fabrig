use super::fixtures::{
    Client, FIRST_RETRY, FIRST_TURN, INITIAL_TASK_WATCH, NEXT_RETRY, NEXT_TURN, RUN, RUN_ATTEMPT, SUBJECT_TASK,
    run_subject,
};
use crate::{
    Down, Told,
    contract::{ProvisionalTurnName, Subject, WatchEnd},
};
use skein_lib::{Duration, Time};

const FIRST_NAME: ProvisionalTurnName =
    ProvisionalTurnName { attempt: RUN_ATTEMPT, number: FIRST_TURN, retry: FIRST_RETRY };
const NEXT_NAME: ProvisionalTurnName = ProvisionalTurnName { number: NEXT_TURN, ..FIRST_NAME };
const RETRIED: ProvisionalTurnName = ProvisionalTurnName { retry: NEXT_RETRY, ..FIRST_NAME };
const STREAMED: &[Told] = &[Told::Changed { handle: RUN }, Told::Text { handle: RUN }];
#[derive(Debug)]
struct Cut {
    case: &'static str,
    first: &'static [u8],
    next: &'static [u8],
    expected: &'static [u8],
    from: u32,
}
const CUTS: &[Cut] = &[
    Cut { case: "ASCII tail", first: b"ab", next: b"cdef", expected: b"cdef", from: 2 },
    Cut { case: "UTF-8 tail", first: "aé".as_bytes(), next: "界".as_bytes(), expected: "界".as_bytes(), from: 3 },
];

#[test]
fn a_run_s_text_is_held_past_its_offset_and_told() {
    let mut c = Client::running();
    c.run(FIRST_TURN, FIRST_RETRY, 0, b"ab");
    assert_eq!(c.told().as_ref(), STREAMED);
    c.run(FIRST_TURN, FIRST_RETRY, 1, b"bc");
    let text = c.domain.text(RUN).unwrap();
    assert_eq!(text.text.bytes(), b"abc");
    assert_eq!((text.from, text.through), (0, 3));
    assert!(!text.cut);
    assert_eq!(c.told().as_ref(), STREAMED);
    c.run(FIRST_TURN, FIRST_RETRY, 5, b"x");
    assert_eq!(c.domain.text(RUN).unwrap().text.bytes(), b"abc");
    assert!(c.told().is_empty());
}

#[test]
fn a_later_turn_s_text_never_resets_an_earlier_one() {
    let mut c = Client::running();
    c.run(FIRST_TURN, FIRST_RETRY, 0, b"ab");
    let text = c.domain.text(RUN).unwrap();
    assert_eq!((text.turn, text.text.bytes()), (FIRST_NAME, b"ab".as_slice()));
    assert_eq!(c.told().as_ref(), STREAMED);
    c.run(NEXT_TURN, FIRST_RETRY, 0, b"c");
    let text = c.domain.text(RUN).unwrap();
    assert_eq!((text.turn, text.text.bytes(), text.from), (NEXT_NAME, b"c".as_slice(), 0));
    assert_eq!(c.told().as_ref(), STREAMED);
    c.run(FIRST_TURN, FIRST_RETRY, 2, b"d");
    let text = c.domain.text(RUN).unwrap();
    assert_eq!((text.turn, text.text.bytes(), text.from), (NEXT_NAME, b"c".as_slice(), 0));
    assert!(c.told().is_empty());
}

#[test]
fn a_later_retry_replaces_the_turn_s_earlier_text() {
    let mut c = Client::running();
    c.run(FIRST_TURN, FIRST_RETRY, 0, b"ab");
    c.told();
    c.run(FIRST_TURN, NEXT_RETRY, 3, b"new");
    let text = c.domain.text(RUN).unwrap();
    assert_eq!((text.turn, text.text.bytes(), text.from), (RETRIED, b"new".as_slice(), 3));
    assert!(text.cut);
    assert_eq!(c.told().as_ref(), STREAMED);
    c.run(FIRST_TURN, FIRST_RETRY, 2, b"d");
    let text = c.domain.text(RUN).unwrap();
    assert_eq!((text.turn, text.text.bytes(), text.from), (RETRIED, b"new".as_slice(), 3));
    assert!(c.told().is_empty());
}

#[test]
fn a_dropped_run_watch_continues_from_the_offset_held() {
    let mut c = Client::running();
    c.run(FIRST_TURN, FIRST_RETRY, 0, b"abc");
    c.told();
    c.end(c.name(run_subject()), WatchEnd::Dropped);
    c.told();
    c.at(Time::ZERO.saturating_add(Duration::from_millis(80)));
    let downs = c.downs();
    let [Down::Continue { watch, subject }] = downs.as_ref() else {
        panic!("continued run");
    };
    assert_ne!(*watch, INITIAL_TASK_WATCH);
    assert_eq!(*subject, Subject::Run { task: SUBJECT_TASK, turn: Some(FIRST_NAME), offset: 3 });
    c.run(FIRST_TURN, FIRST_RETRY, 3, b"d");
    assert_eq!(c.domain.text(RUN).unwrap().text.bytes(), b"abcd");
    assert_eq!(c.told().as_ref(), STREAMED);
}

#[test]
fn provisional_text_from_before_a_restart_is_dropped_at_the_next_delivery() {
    let mut c = Client::running();
    c.run(FIRST_TURN, FIRST_RETRY, 0, b"old text");
    c.told();
    c.end(c.name(run_subject()), WatchEnd::Stopping);
    c.told();
    assert_eq!(c.domain.text(RUN).unwrap().text.bytes(), b"old text");
    c.at(Time::ZERO.saturating_add(Duration::from_millis(80)));
    c.downs();
    c.run(FIRST_TURN, FIRST_RETRY, 0, b"new");
    let text = c.domain.text(RUN).unwrap();
    assert_eq!((text.text.bytes(), text.from, text.through, text.cut), (b"new".as_slice(), 0, 3, false));
    assert_eq!(c.told().as_ref(), STREAMED);
}

#[test]
fn text_past_the_turn_s_bound_is_cut_and_marked() {
    for &Cut { case, first, next, expected, from } in CUTS {
        let mut c = Client::running();
        c.env.limits.turn_bytes = 4;
        c.run(FIRST_TURN, FIRST_RETRY, 0, first);
        c.run(FIRST_TURN, FIRST_RETRY, u32::try_from(first.len()).unwrap(), next);
        let text = c.domain.text(RUN).unwrap();
        assert_eq!(text.text.bytes(), expected, "{case}");
        assert_eq!(text.from, from, "{case}");
        assert!(text.cut, "{case}");
    }
}

#[test]
fn writing_is_replaced_whole_on_accepted_empty_deliveries_and_stale_turns_change_nothing() {
    use crate::{Event, Up, contract};
    use alloc::boxed::Box;
    let mut c = Client::running();
    for (turn, id, input, expected) in [
        (NEXT_TURN, b"a".as_slice(), b"first".as_slice(), b"first".as_slice()),
        (FIRST_TURN, b"old", b"stale", b"first"),
        (NEXT_TURN, b"b", b"next", b"next"),
    ] {
        let mut up = super::fixtures::run(SUBJECT_TASK, turn, FIRST_RETRY, 0, b"");
        let Up::Watched { watch, event: contract::WatchEvent::Delivered(contract::Delivery::Run(value)) } = &mut up
        else {
            panic!("fixture")
        };
        *watch = c.name(run_subject());
        value.writing = Some(contract::WritingCall {
            id: contract::Text::new(Box::from(id), 256).unwrap(),
            tool: contract::Text::new(Box::from(b"tool".as_slice()), 64).unwrap(),
            from: 0,
            through: u32::try_from(input.len()).unwrap(),
            input: contract::Text::new(Box::from(input), 65536).unwrap(),
            cut: false,
        });
        c.step(Event::Up { up });
        assert_eq!(c.domain.text(RUN).unwrap().writing.as_ref().unwrap().input.bytes(), expected);
    }
    assert_eq!(c.domain.text(RUN).unwrap().writing.as_ref().unwrap().id.bytes(), b"b");
}

fn cut_delivery(c: &mut Client, from: u32, bytes: &[u8]) {
    let mut up = super::fixtures::run(SUBJECT_TASK, FIRST_TURN, FIRST_RETRY, from, bytes);
    let crate::Up::Watched {
        watch,
        event: crate::contract::WatchEvent::Delivered(crate::contract::Delivery::Run(value)),
    } = &mut up
    else {
        panic!("run delivery");
    };
    *watch = c.name(run_subject());
    value.cut = true;
    c.step(crate::Event::Up { up });
}

#[test]
fn a_delivery_marked_cut_that_continues_what_is_held_extends_it() {
    for (from, bytes, expected) in [(1, b"bc".as_slice(), b"abc".as_slice()), (2, b"c", b"abc")] {
        let mut c = Client::running();
        c.run(FIRST_TURN, FIRST_RETRY, 0, b"ab");
        cut_delivery(&mut c, from, bytes);
        let text = c.domain.text(RUN).unwrap();
        assert_eq!((text.text.bytes(), text.from, text.through), (expected, 0, 3));
        assert!(text.cut);
        c.run(FIRST_TURN, FIRST_RETRY, 3, b"d");
        let text = c.domain.text(RUN).unwrap();
        assert_eq!(text.text.bytes(), b"abcd");
        assert!(text.cut);
    }
}

#[test]
fn a_delivery_marked_cut_past_what_is_held_takes_its_place() {
    let mut c = Client::running();
    c.run(FIRST_TURN, FIRST_RETRY, 0, b"ab");
    cut_delivery(&mut c, 4, b"ef");
    let text = c.domain.text(RUN).unwrap();
    assert_eq!((text.text.bytes(), text.from, text.through), (b"ef".as_slice(), 4, 6));
    assert!(text.cut);
}

#[test]
fn a_run_follower_keeps_the_current_background_snapshot_until_its_end() {
    use crate::{
        Latest,
        contract::{Background, Delivery, RunState, WatchEvent},
    };
    use alloc::boxed::Box;
    use skein_lib::{List, Wall};

    let mut c = Client::running();
    let watch = c.name(run_subject());
    let command =
        Background { description: Some(Box::from(b"Run the exit tests".as_slice())), began: Wall::from_nanos(19) };
    let mut begun = List::with_capacity(1);
    begun.push(command.clone()).unwrap();
    for background in [begun, List::with_capacity(0)] {
        let run = RunState {
            task: SUBJECT_TASK,
            attempt: Some(RUN_ATTEMPT),
            committed_turn: 0,
            writing: None,
            call: None,
            background,
        };
        c.watched(watch, WatchEvent::Delivered(Delivery::RunState(Box::new(run.clone()))));
        assert_eq!(c.told().as_ref(), STREAMED);
        assert_eq!(c.domain.document(RUN).unwrap().latest, Some(&Latest::Jig(Delivery::RunState(Box::new(run)))));
    }
}
