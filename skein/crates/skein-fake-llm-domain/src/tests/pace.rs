//! The first reply can use its selected script's clock range (testing/fakes/llm.md, 2.2).
use super::{CONFIG, Playback, STREAM_CONFIG, empty_menu, piece, pieces_turn, request, says, script};
use crate::api::{Caching, Capture, Error, Line, Pace, Report, Rules, Script, Scripts, Seeds, Turn};
use crate::{Domain, Request};
use skein_lib::bytes::copy_of;
use skein_lib::{Duration, Time};

fn at(seconds: u64) -> Time {
    Time::ZERO.saturating_add(Duration::from_secs(seconds))
}

fn fixed(seconds: u64) -> Pace {
    let delay = Duration::from_secs(seconds);
    Pace { min: delay, max: delay }
}

fn paced(cue: &[u8], turn: Turn, pace: Pace) -> Script {
    Script { pace: Some(pace), ..script(cue, Box::new([turn])) }
}

#[test]
fn a_selected_zero_pace_differs_from_inherited_config_latency() {
    let scripts = Scripts {
        cued: Box::new([paced(b"@main", says(b"system"), fixed(0))]),
        asked: Box::new([script(b"hi", Box::new([says(b"request")]))]),
        otherwise: Box::new([]),
    };
    for (system, seconds, expected) in [(b"@main".as_slice(), 0, b"system".as_slice()), (b"", 1, b"request")] {
        let mut query = request();
        query.system = copy_of(system);
        let domain = Domain::played(&STREAM_CONFIG, 1, scripts.clone(), empty_menu()).expect("admitted scripts");
        let mut play = Playback::from_domain(STREAM_CONFIG, domain, query);
        assert_eq!(play.domain.next_deadline(), Some(at(seconds)));
        let Some(Request::Reply { result: Ok(answer), .. }) = play.fire(seconds) else { panic!("a due reply") };
        assert_eq!(answer.parts.as_ref(), &[crate::api::Part::Text { text: copy_of(expected) }]);
    }
}

#[test]
fn ranged_first_pace_replays_and_draws_anew_for_each_reply() {
    const SEEDS: Seeds = Seeds::Parts { agent: 17, faults: 23, scheduling: 1 };
    const PACE: Pace = Pace { min: Duration::from_millis(100), max: Duration::from_millis(300) };
    let scripts = Scripts {
        cued: Box::new([]),
        asked: Box::new([paced(b"hi", says(b"request"), PACE)]),
        otherwise: Box::new([]),
    };
    let mut query = request();
    // Scoped reads don't draw from the scheduling stream; only first delays do.
    query.caching = Caching::Scope([0; 16]);
    let mut offsets = [[Duration::ZERO; 2]; 2];
    for replay in &mut offsets {
        let domain = Domain::drawn(
            &STREAM_CONFIG,
            SEEDS,
            scripts.clone(),
            empty_menu(),
            Rules { cued: Box::new([]), asked: Box::new([]) },
            Capture::none(),
        )
        .expect("admitted range");
        let mut play = Playback::from_domain(STREAM_CONFIG, domain, query.clone());
        for (index, offset) in replay.iter_mut().enumerate() {
            if index != 0 {
                play.call(super::OTHER_CALL, query.clone());
            }
            let deadline = play.domain.next_deadline().expect("scheduled reply");
            *offset = deadline.saturating_since(play.env.now);
            assert!((PACE.min..=PACE.max).contains(offset));
            let Some(Request::Reply { result: Ok(_), .. }) = play.fire_at(deadline) else { panic!("a due reply") };
        }
    }
    let [first, replay] = offsets;
    let [one, two] = first;
    assert_ne!(one, two, "the next reply draws again");
    assert_eq!(first, replay, "the scheduling seed repeats both draws");
}

#[test]
fn first_pace_admission_checks_order_and_the_inclusive_sixty_second_bound() {
    let past = Duration::from_secs(60).saturating_add(Duration::from_nanos(1));
    for (pace, valid) in [
        (fixed(60), true),
        (Pace { min: Duration::ZERO, max: past }, false),
        (Pace { min: Duration::from_nanos(1), max: Duration::ZERO }, false),
    ] {
        for asked in [false, true] {
            let group = Box::new([paced(b"hi", says(b"reply"), pace)]);
            let (cued, asked): (Box<[Script]>, Box<[Script]>) =
                if asked { (Box::new([]), group) } else { (group, Box::new([])) };
            let scripts = Scripts { cued, asked, otherwise: Box::new([]) };
            let expected = if valid { None } else { Some(Error::InvalidRequest) };
            assert_eq!(Domain::played(&CONFIG, 1, scripts, empty_menu()).err(), expected, "{pace:?}");
        }
    }
}

#[test]
fn a_scripted_failure_uses_the_override_but_an_early_seeded_failure_does_not() {
    let turn = Turn {
        lines: Box::new([Line::Fail { error: Error::Refused, report: Report::none(), credentials: Box::new([]) }]),
        ..says(b"")
    };
    let scripts =
        Scripts { cued: Box::new([]), asked: Box::new([paced(b"hi", turn, fixed(2))]), otherwise: Box::new([]) };
    for (overloaded, seconds, expected) in [(0, 2, Error::Refused), (1000, 1, Error::Overloaded)] {
        let config = crate::Config { overloaded, ..STREAM_CONFIG };
        let domain = Domain::played(&config, 1, scripts.clone(), empty_menu()).expect("admitted failure");
        let mut play = Playback::from_domain(config, domain, request());
        assert_eq!(play.domain.next_deadline(), Some(at(seconds)));
        let Some(Request::Reply { result: Err(failure), .. }) = play.fire(seconds) else { panic!("a due failure") };
        assert_eq!(failure.error, expected);
    }
}

#[test]
fn the_override_only_paces_the_first_piece_and_yields_to_its_hold() {
    for (first_hold, first_deadline) in [(None, 4), (Some(b"first".as_slice()), 0)] {
        let turn = pieces_turn(Box::new([piece(b"a", first_hold), piece(b"b", Some(b"second"))]));
        let domain = Domain::scripted(&STREAM_CONFIG, 1, Box::new([paced(b"@main", turn, fixed(4))]));
        let mut play = Playback::from_domain(STREAM_CONFIG, domain, request());
        assert_eq!(play.domain.next_deadline(), Some(at(first_deadline)));
        let first = if let Some(name) = first_hold {
            let Some(Request::Hold { .. }) = play.fire(first_deadline) else { panic!("the first hold") };
            assert_eq!(play.domain.next_deadline(), None);
            play.release(name);
            assert_eq!(play.domain.next_deadline(), Some(at(1)));
            1_u64
        } else {
            first_deadline
        };
        let Some(Request::Piece { text, .. }) = play.fire(first) else { panic!("the first piece") };
        assert_eq!(text.as_ref(), b"a");
        let second = first.checked_add(1).expect("one configured second later");
        assert_eq!(play.domain.next_deadline(), Some(at(second)));
        let Some(Request::Hold { .. }) = play.fire(second) else { panic!("the second hold") };
        assert_eq!(play.domain.next_deadline(), None);
        play.release(b"second");
        let last = second.checked_add(1).expect("one configured second after release");
        assert_eq!(play.domain.next_deadline(), Some(at(last)));
        let Some(Request::Reply { result: Ok(_), .. }) = play.fire(last) else { panic!("the released reply") };
    }
}
