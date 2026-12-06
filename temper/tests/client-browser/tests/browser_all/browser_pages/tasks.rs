//! Native document scrolling on an addressed agent (temper/docs/design/client/pages/tasks.md, 3–4).
use super::*;

const STORY: &str = "tasks";
const LIST: &[u8] = b"/Demo/tasks?order=recent";
const DETAIL: &[u8] = b"/Demo/tasks/1?order=recent";
const TASK: u32 = 1;
const OLDER: u32 = 2;
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 600;
// One appended reply spans roughly four pages, in addition to the Page Up.
const TO_TAIL: usize = 6;

#[test]
fn tasks_document_follows_only_from_its_live_tail() {
    let tier = Tier::tasks_transcript("tasks-transcript");
    let _model = tier.scripted_model();
    let inputs: Vec<_> = (OLDER..=reading::TASKS_INITIAL).map(reading::tasks_input).collect();
    let inputs: Vec<_> = inputs.iter().map(String::as_str).collect();
    let mut ctl = tier.ctl_face(vec![]);
    let mut stories = Stories::of_person(1);
    let mut steps = temper_client_browser_world::page_opens();
    steps.extend(temper_client_browser_world::scripted_playground_ready());
    steps.extend(tier.ctl_next_chat(TASK, reading::TASKS_TITLE, &inputs));
    stories.begin(STORY, &steps);
    steps.extend(open_and_return());
    steps.extend(earlier_and_follow(&tier));
    let mut reader = Script::new(steps.into_boxed_slice());
    let mut harness = temper_client_browser_world::harness(tier.held_widget_setup()).without_smooth_scrolling();
    stories.assert_done(harness.run(&mut [&mut ctl, &mut reader]));

    tail_in_view(&harness, "opened");
    assert!(box_of(&harness, STORY, "paged-up").0 > box_of(&harness, STORY, "opened").0);
    assert!(box_of(&harness, STORY, "paged-down").0 < box_of(&harness, STORY, "paged-up").0);
    held(&harness, STORY, "head-at-tail", "head-after-page-up");
    held(&harness, STORY, "list-before", "list-back");
    held(&harness, STORY, "detail-before", "detail-forward");
    held(&harness, STORY, "before-earlier", "after-earlier");
    held(&harness, STORY, "away-before", "away-after");
    tail_in_view(&harness, "followed");
}

fn open_and_return() -> Vec<Step> {
    let row = || Find::exactly_named(Role::Link, reading::TASKS_TITLE.as_bytes());
    let head = || Find::exactly_named(Role::Heading { level: 2 }, b"Transcript, as each turn commits");
    let tail = || reply_paragraph(reading::TASKS_INITIAL);
    [Step::Viewport { width: WIDTH, height: HEIGHT }]
        .into_iter()
        .chain(go_in_playground(LIST))
        .chain([
            see(row()),
            mark(row(), "list-before"),
            Step::Person(PersonStep::Press { find: row() }),
            address(DETAIL),
            see(reply(reading::TASKS_INITIAL)),
            gone(Find::named(Role::Log, b"")),
            mark(tail(), "opened"),
            mark(head(), "head-at-tail"),
            Step::Key(Key::PageUp),
            mark(tail(), "paged-up"),
            mark(head(), "head-after-page-up"),
            Step::Key(Key::PageDown),
            mark(tail(), "paged-down"),
            Step::Key(Key::PageUp),
            mark(tail(), "detail-before"),
            Step::Back,
            address(LIST),
            see(row()),
            mark(row(), "list-back"),
            Step::Forward,
            address(DETAIL),
            see(reply(reading::TASKS_INITIAL)),
            mark(tail(), "detail-forward"),
        ])
        .collect()
}

fn earlier_and_follow(tier: &Tier) -> Vec<Step> {
    let earlier = || Find::exactly_named(Role::Button, b"Earlier turns");
    let tail = || reply_paragraph(reading::TASKS_INITIAL);
    let mut steps = vec![
        see(earlier()),
        Step::Key(Key::PageDown),
        Step::Key(Key::PageDown),
        mark(tail(), "before-earlier"),
        // The fixed Playground tag covers the centre of the scrolled transcript's sticky control.
        Step::PressAt { find: earlier(), at: skein_browser::boundary::Point { x: 14, y: 3 } },
        // The small activity page omitted this turn on opening.
        see(reply(OLDER)),
        mark(tail(), "after-earlier"),
        Step::Key(Key::PageUp),
        mark(tail(), "away-before"),
    ];
    steps.extend(tier.ctl_messages(TASK, reading::TASKS_AWAY, &[&reading::tasks_input(reading::TASKS_AWAY)]));
    steps.extend([see(reply(reading::TASKS_AWAY)), mark(tail(), "away-after")]);
    steps.extend((0..TO_TAIL).map(|_| Step::Key(Key::PageDown)));
    steps.extend(tier.ctl_messages(TASK, reading::TASKS_TAIL, &[&reading::tasks_input(reading::TASKS_TAIL)]));
    steps.extend([see(reply(reading::TASKS_TAIL)), mark(reply_paragraph(reading::TASKS_TAIL), "followed")]);
    steps
}

fn reply(turn: u32) -> Find {
    Find::text(reading::tasks_reply(turn).as_bytes())
}

// Measure the reply's paragraph, whose bottom is the committed tail.
fn reply_paragraph(turn: u32) -> Find {
    Find::paragraph_text(reading::tasks_reply_paragraph(turn).as_bytes())
}

fn mark(find: Find, name: &str) -> Step {
    keep_box(find, &format!("{STORY}/{name}"))
}

fn tail_in_view(harness: &Harness, name: &str) {
    let (top, height) = box_of(harness, STORY, name);
    assert!((1..=i64::from(HEIGHT)).contains(&(top + height)), "{name}: committed tail is in view");
}
