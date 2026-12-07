//! Native keyboard scrolling and layout of an addressed agent's transcript (temper/docs/design/client/pages/tasks.md, 3–4).
use super::*;
use skein_browser::boundary::Point;

const STORY: &str = "tasks";
const LIST: &[u8] = b"/Demo/tasks";
const DETAIL: &[u8] = b"/Demo/tasks/1";
const TASK: u32 = 1;
const OLDER: u32 = 2;
const INITIAL: u32 = reading::TASKS_INITIAL;
const DESKTOP: Step = Step::Viewport { width: 1366, height: 745 };
const PHONE_WIDTH: u32 = 390;
const PHONE_HEIGHT: u32 = 600;
const PHONE_PORT_HEIGHT: u32 = PHONE_HEIGHT * 3 / 5;
const TRANSCRIPT: &[u8] = b"Transcript, as each turn commits";

#[test]
fn tasks_transcript_scrolls_in_its_own_box() {
    let tier = Tier::tasks_transcript("tasks-transcript");
    let _model = tier.scripted_model();
    let inputs: Vec<_> = (OLDER..=INITIAL).map(reading::tasks_input).collect();
    let inputs: Vec<_> = inputs.iter().map(String::as_str).collect();
    let mut ctl = tier.ctl_face(vec![]);
    let mut stories = Stories::of_person(1);
    let mut steps = temper_client_browser_world::page_opens();
    steps.extend(temper_client_browser_world::scripted_playground_ready());
    steps.extend(tier.ctl_next_chat(TASK, reading::TASKS_TITLE, &inputs));
    stories.begin("Tasks native keys and history", &steps);
    steps.extend(open_and_return());
    stories.begin("Tasks earlier turns and new commits", &steps);
    steps.extend(earlier_and_follow(&tier));
    stories.begin("Tasks phone scrollport", &steps);
    steps.extend(phone());
    let mut reader = Script::new(steps.into_boxed_slice());
    let mut harness = temper_client_browser_world::harness(tier.held_widget_setup()).without_smooth_scrolling();
    stories.assert_done(harness.run(&mut [&mut ctl, &mut reader]));

    check_history_and_keys(&harness);
    check_earlier_and_follow(&harness);
    check_phone(&harness);
}

fn open_and_return() -> Vec<Step> {
    let mut steps = vec![DESKTOP];
    steps.extend(go_in_playground(LIST));
    steps.extend([see(row()), mark(row(), "list/before")]);
    steps.extend(open(INITIAL));
    steps.push(gone(Find::named(Role::Log, b"")));
    steps.extend(layout("opened"));
    steps.extend(picture("opened", INITIAL));
    steps.extend(focus_port());
    steps.extend(picture("focused", INITIAL));
    steps.extend(scroll(Key::PageUp, "up", INITIAL));
    steps.extend(scroll(Key::PageDown, "down", INITIAL));
    steps.extend(scroll(Key::PageUp, "before-end", INITIAL));
    steps.extend(scroll(Key::End, "end", INITIAL));
    steps.extend(scroll(Key::PageUp, "saved", INITIAL));
    steps.extend([Step::Back, address(LIST), see(row()), mark(row(), "list/back")]);
    steps.extend([Step::Forward, address(DETAIL), see(reply(INITIAL))]);
    steps.extend(picture("forward", INITIAL));
    // Following the list link again creates a fresh entry, not a traversal.
    steps.extend([Step::Back, address(LIST), see(row())]);
    steps.extend(open(INITIAL));
    steps.extend(picture("fresh", INITIAL));
    steps
}

fn earlier_and_follow(tier: &Tier) -> Vec<Step> {
    let mut steps = vec![gone(reply(OLDER)), see(earlier())];
    steps.extend(focus_port());
    steps.extend(scroll(Key::PageUp, "before-earlier", INITIAL));
    steps.extend([
        Step::Person(PersonStep::Press { find: earlier() }),
        see(reply(OLDER)),
        mark(reply(OLDER), "prepended"),
    ]);
    steps.extend(picture("after-earlier", INITIAL));
    steps.push(gone(latest()));
    steps.extend(tier.ctl_messages(TASK, reading::TASKS_AWAY, &[&reading::tasks_input(reading::TASKS_AWAY)]));
    steps.extend([see(reply(reading::TASKS_AWAY)), see(latest())]);
    steps.extend(picture("away-after", INITIAL));
    steps.extend([Step::Person(PersonStep::Press { find: latest() }), gone(latest())]);
    steps.extend(picture("latest", reading::TASKS_AWAY));
    steps.extend(tier.ctl_messages(TASK, reading::TASKS_TAIL, &[&reading::tasks_input(reading::TASKS_TAIL)]));
    steps.extend([see(reply(reading::TASKS_TAIL)), gone(latest())]);
    steps.extend(picture("followed", reading::TASKS_TAIL));
    steps
}

fn phone() -> Vec<Step> {
    let turn = reading::TASKS_TAIL;
    let mut steps =
        vec![Step::Viewport { width: PHONE_WIDTH, height: PHONE_HEIGHT }, Step::Back, address(LIST), see(row())];
    steps.extend(open(turn));
    // The top of the port can be behind the sticky rail after the browser scrolls.
    // Press midway down its clock gutter, then measure page stability from there.
    steps.extend(focus_port_at(PHONE_PORT_HEIGHT / 2));
    steps.push(mark(Find::exactly_named(Role::Region, TRANSCRIPT), "phone/column"));
    steps.extend(layout("phone"));
    steps.extend(picture("phone", turn));
    steps.extend(scroll(Key::PageUp, "phone-up", turn));
    steps.extend(scroll(Key::PageDown, "phone-down", turn));
    steps
}

fn row() -> Find {
    Find::exactly_named(Role::Link, reading::TASKS_TITLE.as_bytes())
}
fn earlier() -> Find {
    Find::exactly_named(Role::Button, b"Earlier turns")
}
fn latest() -> Find {
    Find::exactly_named(Role::Button, "Latest ↓".as_bytes())
}
fn port() -> Find {
    Find::exactly_named(Role::Region, b"Transcript turns")
}
fn reply(turn: u32) -> Find {
    // The full paragraph may be clipped. Its bottom is where the committed words end.
    Find::paragraph_text(reading::tasks_reply_paragraph(turn).as_bytes()).within(Box::new([port().target]))
}
fn open(turn: u32) -> [Step; 3] {
    [Step::Person(PersonStep::Press { find: row() }), address(DETAIL), see(reply(turn))]
}
fn focus_port() -> [Step; 2] {
    // Start just below the 28 px fade on desktop.
    focus_port_at(32)
}
fn focus_port_at(y: u32) -> [Step; 2] {
    // Click in the clock gutter, not on a disclosure or the Latest button.
    [Step::PressAt { find: port(), at: Point { x: 4, y } }, Step::Focused(port())]
}
fn scroll(key: Key, name: &str, turn: u32) -> [Step; 5] {
    let [port_box, head, words] = picture(name, turn);
    [Step::Focused(port()), Step::Key(key), port_box, head, words]
}
fn layout(name: &str) -> [Step; 4] {
    let facts = Find::named(Role::Group, b"").within(Box::new([Find::exactly_named(Role::Main, b"").target]));
    [
        mark(
            Find::exactly_named(Role::Heading { level: 1 }, reading::TASKS_TITLE.as_bytes()),
            &format!("{name}/title"),
        ),
        mark(facts, &format!("{name}/facts")),
        mark(Find::exactly_named(Role::Button, b"Raw"), &format!("{name}/raw")),
        mark(earlier(), &format!("{name}/earlier")),
    ]
}
fn picture(name: &str, turn: u32) -> [Step; 3] {
    [
        mark(port(), &format!("{name}/port")),
        mark(Find::exactly_named(Role::Heading { level: 2 }, TRANSCRIPT), &format!("{name}/head")),
        mark(reply(turn), &format!("{name}/reply")),
    ]
}
fn mark(find: Find, name: &str) -> Step {
    Step::KeepRect { find, name: format!("{STORY}/{name}").into_bytes().into() }
}

fn check_history_and_keys(harness: &Harness) {
    let opened = Position::read(harness, "opened");
    opened.assert_tail();
    opened.assert_head_above(harness);
    assert!(bounds(harness, "opened/title").y >= 0, "opening the transcript leaves its title on screen");
    let focused = Position::read(harness, "focused");
    check_paging(&focused, &Position::read(harness, "up"), &Position::read(harness, "down"));
    let before_end = Position::read(harness, "before-end");
    let end = Position::read(harness, "end");
    focused.same_page(&before_end);
    focused.same_page(&end);
    assert!(before_end.reply_bottom() > before_end.port.height, "End starts above the tail");
    end.assert_tail();

    assert_eq!(bounds(harness, "list/before"), bounds(harness, "list/back"), "Back restores the Tasks list");
    let saved = Position::read(harness, "saved");
    let forward = Position::read(harness, "forward");
    let fresh = Position::read(harness, "fresh");
    assert!(saved.reply_bottom() > saved.port.height, "the saved detail is above its tail");
    saved.same_reply_offset(&forward);
    fresh.assert_tail();
    assert!(fresh.reply_bottom() < forward.reply_bottom(), "fresh entry starts at the end, not the saved offset");
}

fn check_earlier_and_follow(harness: &Harness) {
    let before = Position::read(harness, "before-earlier");
    let away = Position::read(harness, "after-earlier");
    assert!(
        before.reply.y < before.port.bottom() && before.reply_bottom() > before.port.height,
        "reading back in the turn"
    );
    assert!(bounds(harness, "prepended").bottom() <= away.reply.y, "Earlier adds a turn above the surviving turn");
    before.same_page(&away);
    before.same_reply_offset(&away);

    let appended = Position::read(harness, "away-after");
    away.same_reply_offset(&appended);
    let latest = Position::read(harness, "latest");
    let followed = Position::read(harness, "followed");
    for next in [&appended, &latest, &followed] {
        away.same_page(next);
    }
    latest.assert_tail();
    followed.assert_tail();
}

fn check_phone(harness: &Harness) {
    let phone = Position::read(harness, "phone");
    let column = bounds(harness, "phone/column");
    assert_eq!(phone.port.height, i64::from(PHONE_PORT_HEIGHT), "phone port takes 60% of the screen");
    assert!(0 <= column.x && column.right() <= i64::from(PHONE_WIDTH), "Tasks column fits on the phone: {column:?}");
    assert!(column.x <= phone.port.x && phone.port.right() <= column.right(), "phone port fits in the Tasks column");
    phone.assert_head_above(harness);
    phone.assert_tail();
    check_paging(&phone, &Position::read(harness, "phone-up"), &Position::read(harness, "phone-down"));
}

fn check_paging(start: &Position<'_>, up: &Position<'_>, down: &Position<'_>) {
    start.same_page(up);
    start.same_page(down);
    assert!(up.reply_bottom() > start.reply_bottom() && up.reply_bottom() > up.port.height, "Page Up leaves the tail");
    assert!(down.reply_bottom() < up.reply_bottom(), "Page Down moves toward the tail");
}

struct Position<'a> {
    name: &'a str,
    port: Bounds,
    head: Bounds,
    reply: Bounds,
}
impl<'a> Position<'a> {
    fn read(harness: &Harness, name: &'a str) -> Self {
        Self {
            name,
            port: bounds(harness, &format!("{name}/port")),
            head: bounds(harness, &format!("{name}/head")),
            reply: bounds(harness, &format!("{name}/reply")),
        }
    }
    fn reply_bottom(&self) -> i64 {
        self.reply.bottom() - self.port.y
    }
    fn assert_tail(&self) {
        // The row's padding and the optional “now” line follow its last words.
        const TAIL_ROOM: i64 = 64;
        let bottom = self.reply_bottom();
        assert!(
            bottom > 0 && (0..=TAIL_ROOM).contains(&(self.port.height - bottom)),
            "{}: committed tail {bottom} is not at the bottom of {:?}",
            self.name,
            self.port
        );
    }
    fn assert_head_above(&self, harness: &Harness) {
        assert!(self.head.bottom() <= self.port.y, "{}: transcript heading is above the port", self.name);
        for part in ["title", "facts", "raw", "earlier"] {
            let item = bounds(harness, &format!("{}/{part}", self.name));
            assert!(item.height > 0 && item.bottom() <= self.port.y, "{}: {part} is above the port", self.name);
        }
    }
    fn same_page(&self, after: &Self) {
        assert_eq!(self.port, after.port, "{} -> {}: port stays put", self.name, after.name);
        assert_eq!(self.head, after.head, "{} -> {}: heading stays put", self.name, after.name);
    }
    fn same_reply_offset(&self, after: &Self) {
        assert!(
            (self.reply_bottom() - after.reply_bottom()).abs() <= 1,
            "{} -> {}: reply offset moved from {} to {}",
            self.name,
            after.name,
            self.reply_bottom(),
            after.reply_bottom()
        );
        assert_eq!(self.reply.height, after.reply.height, "reply height stays");
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Bounds {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
}
impl Bounds {
    fn right(&self) -> i64 {
        self.x + self.width
    }
    fn bottom(&self) -> i64 {
        self.y + self.height
    }
}
fn bounds(harness: &Harness, name: &str) -> Bounds {
    let key = format!("{STORY}/{name}");
    let kept = harness
        .kept()
        .iter()
        .find(|kept| kept.name.as_ref() == key.as_bytes())
        .unwrap_or_else(|| panic!("{key}: kept rectangle"));
    let mut coords = std::str::from_utf8(&kept.value).expect("rectangle text").split_ascii_whitespace();
    let mut next = || coords.next().expect("rectangle coordinate").parse().expect("whole CSS pixels");
    Bounds { x: next(), y: next(), width: next(), height: next() }
}
