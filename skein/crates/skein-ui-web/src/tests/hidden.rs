use crate::{
    hidden::{Hidden, LetGo, Report, keeps_stream},
    transport::StreamDuty,
};
use skein_lib::{Duration, Time};

const DELAY: Duration = Duration::from_secs(60);

fn at(seconds: u64) -> Time {
    Time::ZERO.saturating_add(Duration::from_secs(seconds))
}

#[test]
fn only_shared_protocol_names_keep_the_stream() {
    for (protocol, keep) in [
        (Some("h2"), true),
        (Some("h2c"), true),
        (Some("h3"), true),
        (Some("h3-29"), true),
        (Some("h3-42"), true),
        (Some("h3-"), false),
        (Some("h3-draft"), false),
        (Some("http/1.1"), false),
        (Some("http/1.0"), false),
        (Some(""), false),
        (Some("spdy/3.1"), false),
        (None, false),
    ] {
        assert_eq!(keeps_stream(protocol), keep, "{protocol:?}");
    }
}

#[test]
fn a_hidden_tab_with_a_shared_stream_has_no_deadline() {
    let mut hidden = Hidden::new(DELAY);
    hidden.visibility(true, Time::ZERO, Some("h2"));
    assert_eq!(hidden.deadline(), None);
    for time in [59, 60, 3600] {
        assert_eq!(hidden.fire(at(time)), None);
    }
}

#[test]
fn the_stream_goes_a_minute_after_the_tab_hides() {
    let mut hidden = Hidden::new(DELAY);
    hidden.visibility(true, Time::ZERO, Some("http/1.1"));
    assert_eq!(hidden.deadline(), Some(at(60)));
    let before = hidden.fire(at(59));
    let due = hidden.fire(at(60));
    let after = hidden.fire(at(61));
    assert_eq!((before, due, after), (None, Some(LetGo), None));
}

#[test]
fn showing_the_tab_before_the_delay_cancels_it() {
    let mut hidden = Hidden::new(DELAY);
    hidden.visibility(true, Time::ZERO, Some("http/1.1"));
    assert_eq!(hidden.visibility(false, at(59), None), Some((Report::Shown, None)));
    assert_eq!(hidden.deadline(), None);
    assert_eq!(hidden.fire(at(60)), None);
}

#[test]
fn visibility_is_reported_once_per_change() {
    let mut hidden = Hidden::new(DELAY);
    assert_eq!(hidden.visibility(false, Time::ZERO, None), None);
    assert_eq!(hidden.visibility(true, Time::ZERO, Some("http/1.1")), Some((Report::Hidden, None)));
    assert_eq!(hidden.visibility(true, at(1), Some("h2")), None);
    assert_eq!(hidden.deadline(), Some(at(60)));
    assert_eq!(hidden.visibility(false, at(2), None), Some((Report::Shown, None)));
    assert_eq!(hidden.visibility(false, at(3), None), None);
    assert_eq!(hidden.visibility(true, at(4), Some("h2")), Some((Report::Hidden, None)));
    assert_eq!(hidden.deadline(), None);
}

#[test]
fn an_opening_while_hidden_waits_for_shown() {
    let mut hidden = Hidden::new(DELAY);
    hidden.visibility(true, Time::ZERO, Some("h2"));
    let opening = StreamDuty::Open { path: b"/events".as_slice().into(), headers: vec![], bound: 16 };
    let held = hidden.carry(opening.clone());
    let shown = hidden.visibility(false, at(1), None);
    assert_eq!((held, shown), (None, Some((Report::Shown, Some(opening)))));
}
