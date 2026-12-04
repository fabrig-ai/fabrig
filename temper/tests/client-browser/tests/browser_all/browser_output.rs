//! Following a live job's output in Chromium (temper/docs/design/client/pages/task-output.md, 4 and 8).
use skein_browser::boundary::Key;
use skein_fake_person::{Find, Found, Next, Step as PersonStep, Target};
use skein_fake_person_browser::{BrowserFace, Harness, Lent, Play, Script, Step};
use skein_lib::Time;
use skein_ui::Role;
use temper_client_browser_world::{ABSENT, Stories, Tier, WITHIN, harness, output_job, page_address, page_opens};

const STORY: &str = "19, a job's output followed";
const LOG: &[u8] = b"Output of hook `.temper/hooks/close`";
const END: &[u8] = b"Ended: exit 0 after ";

#[test]
fn a_jobs_page_follows_its_hook_to_its_end() {
    let (tier, mut forge, address) = Tier::output_job();
    let _model = tier.scripted_model();
    let mut owner = tier.ctl_output_job(address);
    let mut stories = Stories::of_person(1);
    let mut steps = page_opens();
    stories.begin(STORY, &steps);
    steps.extend(open_job());
    steps.extend(tier.release_output_hook());
    steps.extend(follow_output());
    let mut reader = Reader(Script::new(steps.into_boxed_slice()));
    let mut browser = harness(tier.held_setup());
    stories.assert_done(
        browser.run_lending(&mut [&mut owner, &mut reader], &mut [Lent { name: b"output forge", peer: &mut forge }]),
    );
    for (log, line) in [
        ("first-view", "fifth"),
        ("later-view", "ninth"),
        ("away", "reading"),
        ("away-later", "still-reading"),
        ("back", "latest"),
        ("finished", "end"),
    ] {
        in_view(&browser, log, line);
    }
    let (before, height) = bounds(&browser, "reading");
    let (after, later_height) = bounds(&browser, "still-reading");
    let (top, _) = bounds(&browser, "away");
    let (later_top, later_log_height) = bounds(&browser, "away-later");
    let shift = (after - later_top) - (before - top);
    assert!(shift.abs() <= 1, "{STORY}: more output moved the line by {shift}px within the log");
    assert_eq!(height, later_height, "{STORY}: the line's height changed");
    assert!(
        bounds(&browser, "unfollowed").0 >= later_top + later_log_height,
        "{STORY}: the new tail drew below the scrolled log's view"
    );
}

// Read the whole end line: the clock gives its duration, not a fixture constant.
struct Reader(Script);
impl Play for Reader {
    fn next(&mut self, face: &mut BrowserFace<'_>, now: Time) -> Next<Box<[u8]>> {
        match self.0.next(face, now) {
            Next::Done => {}
            next => return next,
        }
        match face.find_boxed(&log_text(END)) {
            Found::Pending => Next::Wait { until: None },
            Found::Absent => panic!("{STORY}: the observed end line disappeared"),
            Found::Node(node) => {
                let seen = face.seen(node).expect("end line's observation");
                let words = std::str::from_utf8(&seen.name).expect("UTF-8 end line");
                let seconds = words.strip_prefix("Ended: exit 0 after ").and_then(|text| text.strip_suffix(" s."));
                assert!(
                    seconds.is_some_and(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())),
                    "{STORY}: end line {words:?}"
                );
                Next::Done
            }
        }
    }

    fn next_wake(&self, face: &BrowserFace<'_>, now: Time, runnable: bool) -> Option<Time> {
        self.0.next_wake(face, now, runnable)
    }

    fn at(&self) -> u32 {
        self.0.at()
    }

    fn check_deadline(&mut self, face: &mut BrowserFace<'_>, now: Time) {
        self.0.check_deadline(face, now);
    }
}

fn open_job() -> [Step; 4] {
    [
        Step::Viewport { width: 1000, height: 480 },
        Step::Person(PersonStep::Go { address: page_address(format!("/tasks/{}", output_job::JOB).as_bytes()) }),
        see(Find::exactly_named(Role::Region, b"Output")),
        see(process(b"running since")),
    ]
}

fn follow_output() -> Vec<Step> {
    let latest = || Find::exactly_named(Role::Button, b"Latest");
    vec![
        see(line(5)),
        keep_box(log(), b"first-view"),
        keep_box(line(5), b"fifth"),
        see(line(9)),
        keep_box(log(), b"later-view"),
        keep_box(line(9), b"ninth"),
        gone(latest()),
        Step::Key(Key::PageUp),
        Step::Key(Key::PageUp),
        see(latest()),
        keep_box(log(), b"away"),
        keep_box(line(2), b"reading"),
        gone(line(15)),
        see(line(15)),
        keep_box(log(), b"away-later"),
        keep_box(line(2), b"still-reading"),
        keep_box(line(15), b"unfollowed"),
        see(latest()),
        Step::Person(PersonStep::Press { find: latest() }),
        gone(latest()),
        see(process(b"running since")),
        see(line(17)),
        keep_box(log(), b"back"),
        keep_box(line(17), b"latest"),
        see(line(output_job::LAST_LINE)),
        see(log_text(END)),
        keep_box(log(), b"finished"),
        keep_box(log_text(END), b"end"),
        see(process(b"exit 0")),
        // After the trace, inspect the DOM's pipe marks, without interrupting the live reading steps.
        pipe_marks(),
    ]
}

fn pipe_marks() -> Step {
    use std::fmt::Write as _;
    // These are full lines from just one pipe each. Every third line has a
    // marked run, and no stdout line does. Text-only DOM nodes do not affect
    // the line ordinal.
    let mut selector = String::from("[role=log]");
    for number in (3..=output_job::LAST_LINE).step_by(3) {
        write!(
            selector,
            ":has(> :nth-child({number}).temper-output-stderr, > :nth-child({number}) .temper-output-stderr)"
        )
        .expect("stderr selector");
    }
    selector.push_str(
        ":not(:has(> :not(:nth-child(3n)).temper-output-stderr, > :not(:nth-child(3n)) .temper-output-stderr))",
    );
    Step::Keep {
        selector: selector.into_bytes().into(),
        attribute: Some(b"aria-label".as_slice().into()),
        name: b"stderr marks".as_slice().into(),
    }
}

fn process(words: &[u8]) -> Find {
    Find::named(Role::Button, words)
        .within(Box::new([Target::ExactRole { role: Role::Region, name: b"Output".as_slice().into() }]))
}
fn log() -> Find {
    Find::exactly_named(Role::Log, LOG)
}
fn log_text(words: &[u8]) -> Find {
    Find::text(words).within(Box::new([Target::ExactRole { role: Role::Log, name: LOG.into() }]))
}
fn line(number: u8) -> Find {
    log_text(format!("Hook line {number:02}:").as_bytes())
}
fn see(find: Find) -> Step {
    Step::Person(PersonStep::See { find, within: WITHIN })
}
fn gone(find: Find) -> Step {
    Step::Person(PersonStep::Gone { find, within: ABSENT })
}
fn keep_box(find: Find, name: &[u8]) -> Step {
    Step::KeepBox { find, name: name.into() }
}

fn bounds(browser: &Harness, name: &str) -> (i64, i64) {
    let kept = browser
        .kept()
        .iter()
        .find(|value| value.name.as_ref() == name.as_bytes())
        .unwrap_or_else(|| panic!("{STORY}: no box for {name}"));
    let (y, height) = std::str::from_utf8(&kept.value).expect("box as text").split_once(' ').expect("y and height");
    (y.parse().expect("signed y"), height.parse().expect("line height"))
}
fn in_view(browser: &Harness, log: &str, line: &str) {
    let (top, height) = bounds(browser, log);
    let (y, line_height) = bounds(browser, line);
    assert!(
        top <= y && y + line_height <= top + height,
        "{STORY}: {line} at {y}+{line_height} is outside {log} at {top}+{height}"
    );
}
