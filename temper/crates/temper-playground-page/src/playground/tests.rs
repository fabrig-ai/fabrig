use super::*;
use skein_ui_web::bridge::{Printed, Stream};

#[test]
fn the_figures_name_their_units_and_keep_fractional_parts() {
    for (now, expected) in [(0, "World time 00:00:00.000"), (3_723_456_789_000, "World time 01:02:03.456")] {
        assert_eq!(time_words(elapsed_millis(Time::from_nanos(now))), expected);
    }
    for (bytes, expected) in [(0, "Memory high water 0.0 MiB"), (13_107_200, "Memory high water 12.5 MiB")] {
        assert_eq!(memory_words(memory_tenths(bytes)), expected);
    }
    for (nanos, expected) in [(0, "Longest slice 0.000 ms"), (2_345_678, "Longest slice 2.345 ms")] {
        assert_eq!(slice_words(slice_micros(Duration::from_nanos(nanos))), expected);
    }
    assert!(memory_words(memory_tenths(u64::MAX)).ends_with(" MiB"));
    assert!(slice_words(slice_micros(Duration::from_nanos(u64::MAX))).ends_with(" ms"));
    assert!(time_words(elapsed_millis(Time::from_nanos(u64::MAX))).starts_with("World time "));
}

#[test]
fn unchanged_figure_text_and_attributes_need_no_writes() {
    const TENFOLD: Speed = Speed(10_000);
    // Start at whole displayed units so one additional nanosecond or byte cannot change them.
    const NOW: u64 = 2_000_000;
    const SLICE: u64 = 2_000;
    let reading = |extra| Some((Time::from_nanos(NOW + extra), MIB + extra, Duration::from_nanos(SLICE + extra)));
    let mut figures = Figures::new();
    figures.update(reading(0), TENFOLD, false);
    for extra in [0, 1] {
        assert_eq!(figures.update(reading(extra), TENFOLD, false), FigureWrites::default());
    }
}

#[test]
fn the_speeds_are_the_frames_words() {
    for (speed, words) in [(0, "Paused"), (500, "½×"), (1000, "1×"), (10_000, "10×")] {
        assert_eq!(speed_words(Speed(speed)), words);
    }
}

#[test]
fn only_the_services_output_link_supplies_a_path_and_query() {
    let mut printed = Printed {
        process: b"temper serve".as_slice().into(),
        stream: Stream::Output,
        line: b"http://127.0.0.1:7100/sign-in?secret=example&extra=kept".as_slice().into(),
    };
    assert_eq!(printed_link(&printed), Some("/sign-in?secret=example&extra=kept"));
    for (scheme, path) in
        [("http", "/jig/v1/sign-in/link?secret=example&extra=kept"), ("https", "/sign-in?secret=example&extra=kept")]
    {
        printed.line = format!("{scheme}://127.0.0.1:7100{path}").into_bytes().into();
        assert_eq!(printed_link(&printed), Some(path));
    }
    printed.stream = Stream::Error;
    assert_eq!(printed_link(&printed), None);
    printed.stream = Stream::Output;
    printed.process = b"another process".as_slice().into();
    assert_eq!(printed_link(&printed), None);
    printed.process = b"temper serve".as_slice().into();
    for line in [
        "Starting temper serve",
        "/jig/v1/sign-in/link?secret=example",
        "http://host/other?secret=example",
        "http://host/jig/v1/sign-in/link?other=example",
        "http://host/jig/v1/sign-in/link?secret=",
        "http:///jig/v1/sign-in/link?secret=example",
        "http://host/jig/v1/sign-in/link?secret=example#fragment",
        "http://host/jig/v1/sign-in/link?secret=example\n",
        "http://host/jig/v1/sign-in/link?secret=two words",
        "http://host/?next=/jig/v1/sign-in/link?secret=example",
        "ftp://host/jig/v1/sign-in/link?secret=example",
        "http://host/sign-in",
        "http://host/sign-in?other=example",
        "http://host/sign-in?secret=",
        "http://host/sign-in?secret=example#fragment",
    ] {
        printed.line = line.as_bytes().into();
        assert_eq!(printed_link(&printed), None, "{line:?}");
    }
    printed.line = b"https://host/sign-in?secret=example".as_slice().into();
    assert_eq!(printed_link(&printed), Some("/sign-in?secret=example"));
    printed.line = b"http://host/jig/v1/sign-in/link?secret=\xff".as_slice().into();
    assert_eq!(printed_link(&printed), None);
}

#[test]
fn each_frame_control_has_its_report() {
    for (id, expected) in [
        (PAUSE, Control::Pause),
        (HALF, Control::Speed(Speed(500))),
        (ONE, Control::Speed(Speed::ONE)),
        (TEN, Control::Speed(Speed(10_000))),
        (RESET, Control::Reset),
        (START_OVER, Control::Reset),
        (STORY, Control::Story("whiteboard")),
        (LOG, Control::Log),
    ] {
        assert_eq!(control(id, DEFAULT_STORY), Some(expected), "{id}");
    }
    assert_eq!(control(STORY, "unknown"), None);
    assert_eq!(control(APP, DEFAULT_STORY), None);
}

#[test]
fn only_the_guide_replays_and_it_keeps_the_story() {
    assert_eq!(restart(Control::Replay, DEFAULT_STORY), Some((DEFAULT_STORY, PlaygroundEntry::Replay)));
    for id in [RESET, START_OVER, STORY] {
        let control = control(id, DEFAULT_STORY).expect("ordinary frame control");
        assert_eq!(
            restart(control, DEFAULT_STORY),
            Some((DEFAULT_STORY, PlaygroundEntry::Welcome)),
            "{id} opens the welcome"
        );
    }
    assert_eq!(restart(Control::Story("chosen"), DEFAULT_STORY), Some(("chosen", PlaygroundEntry::Welcome)));
}

#[test]
fn only_whiteboard_is_offered_with_its_own_description() {
    assert_eq!(DEFAULT_STORY, "whiteboard");
    let [("whiteboard", description)] = STORIES else { panic!("the frame only offers Whiteboard") };
    assert!(description.contains("Whiteboard") && description.contains("Offline mode"));
    assert_eq!(control(STORY, "a"), None, "Widget is not offered");
}

#[test]
fn the_page_supplies_every_element_the_frame_and_failure_hook_need() {
    let page = include_str!("../../playground/index.html");
    for id in [
        APP,
        FRAME,
        LOADING,
        DESCRIPTION,
        STORY,
        PAUSE,
        HALF,
        ONE,
        TEN,
        RESET,
        LOG,
        TIME,
        MEMORY,
        SLICE,
        PACE,
        VERSION,
        FAILURE,
        FAILURE_WORDS,
        FAILURE_LOG,
        START_OVER,
    ] {
        assert_eq!(page.matches(&format!("id=\"{id}\"")).count(), 1, "{id}");
    }
    for file in ["skein-ui.css", "temper.css", "task-pages.css", "playground.css", "boot.js"] {
        assert!(page.contains(&format!("\"{{bundle}}{file}\"")), "{file}");
    }
    assert!(!page.contains("temper-sign-in"));
    assert!(!page.contains("temper-forge-sign-in"));
    assert!(page.contains("Download temper to use a real model and forge."));
}
