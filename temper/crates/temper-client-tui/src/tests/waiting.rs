use super::fixtures::{
    self as f,
    conversation::{self, Input, goal_delegate, task},
};
use crate::{Scheme, Told, Tui, View, look, theme};
use jig_client::contract as c;
use skein_lib::{Duration, List, Queue, Wall};
use skein_ui::Role;
use skein_ui_screen::{Focus, Frame, Size, render};
use temper_client_domain::Domain;
use temper_client_domain::pages::delegation::{Kind, Tag};
use temper_client_view_parts::shared::{TagForm, since, tag_words};
use temper_fixtures::client_documents::landing_wait;

const ME: u64 = 73;
const SOMEONE_ELSE: u64 = 9;
const GOAL: Tag<'_> = Tag::Way(b"goal");
const QUESTION: Tag<'_> = Tag::Question { party: ME };

#[test]
fn a_waiting_tag_takes_an_article_for_its_name() {
    let words = f::words();
    for (tag, expected) in [
        (GOAL, b"a goal".as_slice()),
        (Tag::Way(b"milestone"), b"a milestone"),
        (Tag::Contract(Kind::Approval), b"an approval"),
        (Tag::Way(b"Audit"), b"an Audit"),
        (Tag::Task, b"a task"),
    ] {
        assert_eq!(tag_words(tag, None, TagForm::Row, words.view()).as_ref(), expected);
    }
}

#[test]
fn a_waiting_question_names_who_is_to_answer() {
    let words = f::words();
    for (me, expected) in
        [(Some(ME), b"your answer".as_slice()), (Some(SOMEONE_ELSE), b"an answer"), (None, b"an answer")]
    {
        assert_eq!(tag_words(QUESTION, me, TagForm::Row, words.view()).as_ref(), expected);
    }
}

#[test]
fn a_start_line_calls_it_a_question() {
    assert_eq!(tag_words(QUESTION, Some(ME), TagForm::Line, f::words().view()).as_ref(), b"a question");
}

#[test]
fn a_bare_tag_names_its_kind_without_an_article() {
    let words = f::words();
    for (tag, expected) in [
        (GOAL, b"goal".as_slice()),
        (QUESTION, b"question"),
        (Tag::Contract(Kind::Report), b"report"),
        (Tag::Task, b"task"),
    ] {
        assert_eq!(tag_words(tag, Some(ME), TagForm::Bare, words.view()).as_ref(), expected);
    }
}

#[test]
fn a_way_tag_replaces_invalid_utf8() {
    assert_eq!(tag_words(Tag::Way(b"g\xffal"), None, TagForm::Row, f::words().view()).as_ref(), b"a g?al");
}

fn at(seconds: u64) -> Wall {
    Wall::from_nanos(f::NOW.as_nanos().saturating_add(Duration::from_secs(seconds).as_nanos()))
}

fn question(number: u64, party: u64, made: Wall) -> c::Task {
    let mut task = goal_delegate(number, b"Which run should the fix start from?", made);
    task.recipes = None;
    task.chip.executor = c::ChipExecutor::Party { party };
    task.chip.phase = c::Phase::Active;
    task.chip.details.phase =
        c::ChipPhase::Person { address: c::PersonAddress::Party(party), taken_by: None, since: None };
    task
}

fn held(number: u64, made: Wall) -> c::Task {
    let mut task = goal_delegate(number, b"Review the other change", made);
    task.chip.phase = c::Phase::Held;
    task.chip.details.phase = c::ChipPhase::Held { reason: c::HoldCategory::Stopped, revision: 1 };
    task.hold = Some(Box::new(c::ChipHold {
        placed: None,
        words: None,
        circle: None,
        account: None,
        source: None,
        reason: c::HoldCategory::Stopped,
        revision: 1,
        before: c::PriorPhase::Active(c::RunStage::Idle),
        escalation: None,
        tries: c::FailureTries { transient: 0, permanent: 0, run: 0, agent: 0, lost: 0, invalid: 0, infrastructure: 0 },
        hold_wait_since: None,
    }));
    task
}

fn input(listed: &[c::Task], documents: &[c::Task]) -> Input {
    let mut chat = task();
    chat.made = f::NOW;
    chat.delegates = List::with_capacity(u32::try_from(listed.len()).unwrap());
    for child in listed {
        chat.delegates.push(c::LiveDelegate { chip: child.chip.clone(), takeover_budget: 0 }).unwrap();
    }
    chat.chip.details.details.live_delegates = chat.delegates.len();
    let reply = conversation::turn(&[c::Block::Text(conversation::text(
        b"Read the notes so far.\n\nHere is what I found.\n\nThe remaining work can run separately.\n\nI will report back when it finishes.",
    ))]);
    Input { task: Some(Box::new(chat)), delegates: documents.into(), rows: Box::new([reply]), ..Input::empty() }
}

fn chat(documents: &[c::Task]) -> Domain {
    conversation::root(&input(documents, documents))
}

fn landing_chat(since: Wall) -> Domain {
    let mut input = input(&[], &[]);
    let task = input.task.as_mut().expect("chat document");
    let wait = landing_wait(task.chip.task, since);
    task.wait = Some(wait.clone());
    task.waits = List::from_boxed(Box::new([wait]));
    task.wait_count = task.waits.len();
    conversation::root(&input)
}

#[test]
fn since_changes_on_the_next_boundary_of_the_displayed_unit() {
    let words = f::words();
    let cases = [
        (24, b"23 s".as_slice(), 25),
        (60, b"59 s", 61),
        (61, b"1 min", 121),
        (145, b"2 min", 181),
        (7_200, b"1 h", 7_201),
        (260_000, b"3 d", 345_601),
    ];
    for (wall, text, next) in cases {
        let (said, tick) = since(at(1), at(wall), words.view());
        assert_eq!((said.as_ref(), tick), (text, Some(at(next))));
    }
}

const GOAL_TITLE: &[u8] = b"Check the release notes";
const GOAL_WORDS: &[u8] = b"Get the after-landing test suite green";
const LONG_TITLE: &[u8] = b"First twenty letters and many other words";
const FULL: Size = Size { columns: 80, rows: 24 };
const TALL: Size = Size { columns: 100, rows: 30 };

fn build(root: &Domain, columns: u16, wall: Wall) -> View {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns });
    let mut view = super::chat::view();
    crate::build(&mut view, &tui, root, wall, &mut Queue::uncapped());
    view
}

fn focus() -> Focus {
    Focus { follow: true, ..Focus::default() }
}

fn frame(view: &View, size: Size) -> (Frame, u16) {
    let mut frame = Frame::new(size);
    let mut focus = focus();
    render(view.tree(), &theme(Scheme::Dark, None), size, &mut focus, &mut frame);
    (frame, focus.rows)
}

#[expect(clippy::disallowed_methods, reason = "the fixture reads frame rows from validated UTF-8")]
fn row_and_rule(printed: &[u8]) -> (usize, &str) {
    let text = core::str::from_utf8(printed).unwrap();
    let mut previous = "";
    for (index, line) in text.lines().enumerate() {
        if line.starts_with('─') {
            return (index, previous.trim_end());
        }
        previous = line;
    }
    unreachable!("box rule is drawn")
}

fn waiting_nodes(view: &View) -> &[skein_ui::Node] {
    let nodes = view.tree().nodes();
    for (index, node) in nodes.iter().enumerate() {
        if node.region == Some(look::WAITS_ON) {
            let end = index.checked_add(usize::try_from(node.size).unwrap()).unwrap();
            return nodes.get(index..end).unwrap();
        }
    }
    &[]
}

#[expect(clippy::disallowed_methods, reason = "the fixture reads frame rows from validated UTF-8")]
fn row_of_last_reply(frame: &[u8]) -> usize {
    for (index, line) in core::str::from_utf8(frame).unwrap().lines().enumerate() {
        if line.trim() == "I will report back when it finishes." {
            return index;
        }
    }
    unreachable!("the last line of the reply is drawn")
}

fn painted(view: &View, text: &str, styles: &[skein_ui::Style]) {
    // The paint is on each span, not on the leaf that carries its run.
    let mut next = 2_usize; // Region, then Paragraph, then the spans.
    for (index, node) in waiting_nodes(view).iter().enumerate() {
        if index != next {
            continue;
        }
        next = next.checked_add(usize::try_from(node.size).unwrap()).unwrap();
        if node.role == Role::Text && f::text(view.tree(), node).as_ref() == text.as_bytes() {
            assert_eq!(node.styles.as_slice(), styles, "waiting span {text:?}");
            return;
        }
    }
    unreachable!("missing waiting span {text:?}");
}

#[test]
fn a_chat_without_delegates_draws_no_waiting_band_even_when_waiting_for_words() {
    for wake in [c::WakeRule::Never, c::WakeRule::Immediate] {
        let mut input = input(&[], &[]);
        input.task.as_mut().unwrap().wake.words = wake;
        let root = conversation::root(&input);
        let view = build(&root, FULL.columns, at(123));
        let (frame, rows) = frame(&view, FULL);
        assert_eq!(rows, FULL.rows.saturating_sub(4));
        assert_eq!(row_and_rule(&frame.text()).1, "");
        assert_eq!(waiting_nodes(&view).len(), 0);
    }
}

#[test]
fn one_waiting_goal_draws_a_painted_band_above_the_box_taking_one_body_row() {
    let live = goal_delegate(7, GOAL_TITLE, f::NOW);
    let mut ended = live.clone();
    ended.result = conversation::cancelled_task().result;
    let ended = conversation::root(&input(core::slice::from_ref(&live), &[ended]));
    let root = chat(&[live]);
    let size = Size { rows: 12, ..FULL };
    let running = build(&root, size.columns, at(123));
    let stopped = build(&ended, size.columns, at(123));
    let (active, active_rows) = frame(&running, size);
    let (ended, ended_rows) = frame(&stopped, size);
    let active = active.text();
    let ended = ended.text();
    let (rule, row) = row_and_rule(&active);
    assert_eq!(row, "◷ Waiting on a goal: Check the release notes · Running · 2 min   Ctrl-g shows it");
    assert_eq!(rule, row_and_rule(&ended).0);
    assert_eq!(active_rows.checked_add(1), Some(ended_rows));
    assert_eq!(row_of_last_reply(&active).checked_add(1), Some(row_of_last_reply(&ended)));
    assert_eq!(waiting_nodes(&stopped).len(), 0);
    assert_eq!(stopped.tick(), None);
    for (words, styles) in [
        ("◷ Waiting on a goal: ", [look::HINT].as_slice()),
        ("Check the release notes", &[]),
        (" · ", &[look::FAINT]),
        ("Running", &[look::HINT]),
        ("2 min", &[look::HINT]),
        ("Ctrl-g shows it", &[look::HINT]),
    ] {
        painted(&running, words, styles);
    }
}

#[test]
fn talks_draw_the_waiting_band_whether_the_talk_is_open_or_not() {
    let delegate = goal_delegate(7, GOAL_TITLE, f::NOW);
    for open in [true, false] {
        let mut input = input(core::slice::from_ref(&delegate), core::slice::from_ref(&delegate));
        input.talk = true;
        input.task.as_mut().unwrap().talk = open.then_some(c::Talk { party: ME, opened: f::NOW, last: f::NOW });
        if open {
            input.rows.get_mut(0).unwrap().source.position = 2;
            input.rows =
                Box::new([conversation::line(1, c::Activity::TalkOpened { party: ME }), input.rows[0].clone()]);
        }
        let root = conversation::root(&input);
        let view = build(&root, FULL.columns, at(123));
        let (frame, body) = frame(&view, FULL);
        assert_eq!(body, FULL.rows.saturating_sub(5));
        assert_eq!(
            row_and_rule(&frame.text()).1,
            "◷ Waiting on a goal: Check the release notes · Running · 2 min   Ctrl-g shows it"
        );
    }
}

#[test]
fn a_question_waiting_on_you_names_your_answer_and_paints_its_state() {
    let root = chat(&[question(7, ME, f::NOW)]);
    let size = Size { columns: 110, ..FULL };
    let view = build(&root, size.columns, at(123));
    let (frame, _) = frame(&view, size);
    let printed = frame.text();
    let row = row_and_rule(&printed).1;
    assert!(
        row.starts_with("◷ Waiting on your answer: Which run should the fix start from? · waiting on you · 2 min  ")
    );
    assert!(row.ends_with("Ctrl-g or ↑ shows it"));
    painted(&view, "waiting on you", &[look::CHAT_WAITING]);
}

fn three() -> Domain {
    let mut first = question(7, ME, f::NOW);
    first.chip.title = c::DocumentText::complete(conversation::text(b"Which run should the fix start on?"));
    chat(&[goal_delegate(5, GOAL_TITLE, at(1)), held(6, at(1)), first])
}

#[test]
fn several_delegates_name_the_first_and_count_the_rest_without_state_or_time() {
    let view = build(&three(), TALL.columns, at(123));
    let (frame, _) = frame(&view, TALL);
    let printed = frame.text();
    let row = row_and_rule(&printed).1;
    assert!(row.starts_with("◷ Waiting on 3: your answer, Which run should the fix start on?, and 2 more  "));
    assert!(row.ends_with("Ctrl-g or ↑ lists them"));
    assert_eq!(view.tick(), None);
}

#[test]
fn the_long_hint_needs_room_for_the_whole_row() {
    const LONG_HINT_FITS: u16 = 99; // Both fixture rows, with their long hint and the two-column gap.
    let single = chat(&[goal_delegate(conversation::DELEGATE, GOAL_WORDS, f::NOW)]);
    let several = three();
    for (root, columns, expected) in [
        (
            &single,
            LONG_HINT_FITS - 1,
            "◷ Waiting on a goal: Get the after-landing test suite green · Running · 2 min      Ctrl-g shows it",
        ),
        (
            &single,
            LONG_HINT_FITS,
            "◷ Waiting on a goal: Get the after-landing test suite green · Running · 2 min  Ctrl-g or ↑ shows it",
        ),
        (
            &single,
            TALL.columns,
            "◷ Waiting on a goal: Get the after-landing test suite green · Running · 2 min   Ctrl-g or ↑ shows it",
        ),
        (
            &several,
            LONG_HINT_FITS - 1,
            "◷ Waiting on 3: your answer, Which run should the fix start on?, and 2 more      Ctrl-g lists them",
        ),
        (
            &several,
            LONG_HINT_FITS,
            "◷ Waiting on 3: your answer, Which run should the fix start on?, and 2 more  Ctrl-g or ↑ lists them",
        ),
    ] {
        let size = Size { columns, ..FULL };
        let view = build(root, columns, at(123));
        assert_eq!(row_and_rule(&frame(&view, size).0.text()).1, expected, "width {columns}");
    }
}

#[test]
fn one_delegate_shortens_its_title_drops_time_state_title_and_then_hint() {
    let root = chat(&[goal_delegate(7, LONG_TITLE, f::NOW)]);
    for (columns, expected, tick) in [
        (
            97,
            "◷ Waiting on a goal: First twenty letters and many other words · Running · 2 min  Ctrl-g shows it",
            Some(at(180)),
        ),
        (77, "◷ Waiting on a goal: First twenty letters… · Running · 2 min  Ctrl-g shows it", Some(at(180))),
        (69, "◷ Waiting on a goal: First twenty letters… · Running  Ctrl-g shows it", None),
        (59, "◷ Waiting on a goal: First twenty letters…  Ctrl-g shows it", None),
        (36, "◷ Waiting on a goal  Ctrl-g shows it", None),
        (35, "◷ Waiting on a goal", None),
        (10, "◷ Waiting ", None),
    ] {
        let size = Size { columns, ..FULL };
        let view = build(&root, columns, at(123));
        let (frame, body) = frame(&view, size);
        assert_eq!(row_and_rule(&frame.text()).1, expected.trim_end(), "width {columns}");
        assert_eq!(body, FULL.rows.saturating_sub(5), "width {columns}");
        assert_eq!(view.tick(), tick, "width {columns}");
    }
}

#[test]
fn several_delegates_shorten_the_title_then_drop_the_detail_and_hint() {
    let root = chat(&[
        goal_delegate(7, LONG_TITLE, at(2)),
        goal_delegate(8, GOAL_TITLE, at(1)),
        goal_delegate(9, GOAL_TITLE, at(1)),
    ]);
    for (columns, expected) in [
        (96, "◷ Waiting on 3: a goal, First twenty letters and many other words, and 2 more  Ctrl-g lists them"),
        (76, "◷ Waiting on 3: a goal, First twenty letters…, and 2 more  Ctrl-g lists them"),
        (33, "◷ Waiting on 3  Ctrl-g lists them"),
        (32, "◷ Waiting on 3"),
    ] {
        let size = Size { columns, ..FULL };
        let view = build(&root, columns, at(123));
        let (frame, body) = frame(&view, size);
        assert_eq!(row_and_rule(&frame.text()).1, expected, "width {columns}");
        assert_eq!(body, FULL.rows.saturating_sub(5), "width {columns}");
        assert_eq!(view.tick(), None);
    }
}

#[test]
fn the_waiting_row_schedules_the_next_change_of_its_displayed_time() {
    let root = chat(&[goal_delegate(7, GOAL_TITLE, at(1))]);
    for (wall, text, next) in [(24, "23 s", 25), (145, "2 min", 181), (7_200, "1 h", 7_201), (260_000, "3 d", 345_601)]
    {
        let view = build(&root, TALL.columns, at(wall));
        painted(&view, text, &[look::HINT]);
        assert_eq!(view.tick(), Some(at(next)));
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden test embeds its frames")]
fn the_chat_waiting_rows_are_their_goldens() {
    use super::goldens::{Golden, check};
    let single = chat(&[goal_delegate(7, GOAL_TITLE, f::NOW)]);
    let several = three();
    let one_80 = build(&single, FULL.columns, at(123));
    let one_100 = build(&single, TALL.columns, at(123));
    let many_80 = build(&several, FULL.columns, at(123));
    let many_100 = build(&several, TALL.columns, at(123));
    for (name, view, size, scheme, want) in [
        (
            "chat-waiting-one-80x24-dark",
            &one_80,
            FULL,
            Scheme::Dark,
            include_bytes!("golden/chat-waiting-one-80x24-dark.txt").as_slice(),
        ),
        (
            "chat-waiting-one-80x24-light",
            &one_80,
            FULL,
            Scheme::Light,
            include_bytes!("golden/chat-waiting-one-80x24-light.txt").as_slice(),
        ),
        (
            "chat-waiting-one-100x30-dark",
            &one_100,
            TALL,
            Scheme::Dark,
            include_bytes!("golden/chat-waiting-one-100x30-dark.txt").as_slice(),
        ),
        (
            "chat-waiting-many-80x24-dark",
            &many_80,
            FULL,
            Scheme::Dark,
            include_bytes!("golden/chat-waiting-many-80x24-dark.txt").as_slice(),
        ),
        (
            "chat-waiting-many-100x30-dark",
            &many_100,
            TALL,
            Scheme::Dark,
            include_bytes!("golden/chat-waiting-many-100x30-dark.txt").as_slice(),
        ),
    ] {
        check(&[Golden {
            name,
            tree: view.tree(),
            scheme,
            size,
            background: Some(theme::palette(scheme)[0].1),
            focus: focus(),
            want,
        }]);
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the golden test embeds its frame")]
fn a_landing_without_delegates_draws_its_waiting_row() {
    use super::goldens::{Golden, check};
    let root = landing_chat(at(3));
    let view = build(&root, FULL.columns, at(123));
    check(&[Golden {
        name: "chat-waiting-landing-80x24-dark",
        tree: view.tree(),
        scheme: Scheme::Dark,
        size: FULL,
        background: Some(theme::palette(Scheme::Dark)[0].1),
        focus: focus(),
        want: include_bytes!("golden/chat-waiting-landing-80x24-dark.txt"),
    }]);
}

mod list {
    use super::*;
    use crate::{Arrow, Event, Own, WaitingPick};
    use conversation::{DELEGATE, TASK, chat_event, chat_limits};
    use jig_client::{Down, Readable, Readout, UnlinkedRequest, Up};
    use skein_lib::Token;
    use temper_client_domain as d;
    use temper_client_protocol_wire as wire;

    const GOAL: u64 = DELEGATE;
    const QUESTION: u64 = 8;
    const MILESTONE: u64 = 9;
    const ANSWER: u64 = 10;
    const LAND: u64 = 11;
    const FAILED: u64 = 12;
    const PROJECT: u32 = 1;
    const MARK: u64 = 10;
    const ENDED_NEWEST: u64 = 14 * 3600 + 5 * 60;
    const ENDED_OLDER: u64 = 12 * 3600 + 41 * 60;
    const ENDED_EARLIEST: u64 = 10 * 3600;
    const NOW_SECONDS: u64 = 14 * 3600 + 20 * 60;
    const ENDED_WINDOW: u32 = 3; // The newest three results exercise Completed, Landed and Failed.
    const BODY: u16 = 20; // 80x24 less the four non-list bands in this fixture.
    const WAYS: &[&[u8]] = &[b"goal", b"land", b"change", b"release", b"report", b"approve", b"milestone"];
    const DRAFT: &[u8] = b"some unfinished words";
    const ANSWER_WORDS: &[u8] = b"Does this test question look right on the most recent build?";

    fn take_up(root: &mut Domain, up: Up) -> Queue<d::Request> {
        chat_event(root, d::Event::Client { event: jig_client::Event::Up { up } })
    }

    fn ended_rows(root: &mut Domain, watch: Token, lines: &[c::TaskLine]) {
        let pending = take_up(
            root,
            Up::Watched {
                watch,
                event: c::WatchEvent::Delivered(c::Delivery::Tasks(Box::new(c::Tasks {
                    rows: List::with_capacity(0),
                    more: false,
                    ended_mark: MARK,
                    live_tail: None,
                }))),
            },
        );
        let mut read = None;
        for request in &pending {
            if let d::Request::Unlinked {
                request:
                    UnlinkedRequest::Down {
                        down: Down::Read { read: token, what: Readable::Jig(c::Read::Tasks { query, .. }) },
                    },
            } = request
                && query.phase == Some(c::PhaseClass::Ended)
            {
                read = Some(*token);
            }
        }
        let read = read.expect("mark requests the ended page");
        take_up(
            root,
            Up::ReadDone {
                read,
                result: Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(Box::new(c::TaskPage {
                    live: List::with_capacity(0),
                    live_after: None,
                    ended_mark: MARK,
                    ended: c::EndedGroup::Rows { rows: List::from_boxed(lines.into()), after: None, cut: false },
                })))),
            },
        );
    }

    fn doc(text: &[u8]) -> c::DocumentText {
        c::DocumentText::complete(conversation::text(text))
    }

    fn ended(child: &c::Task, at_seconds: u64, ending: c::ChipEnding) -> c::TaskLine {
        let mut row = super::super::launchpad::line(child.chip.task, b"", at(at_seconds).as_nanos(), true);
        row.chip.title = child.chip.title.clone();
        row.chip.executor = child.chip.executor.clone();
        row.chip.details.details.ending = Some(ending);
        row.recipes = child.recipes.clone();
        row.requester = c::Requester::Task(TASK);
        row
    }

    fn answer(child: &c::Task) -> c::TaskLine {
        ended(child, ENDED_NEWEST, c::ChipEnding::Done(c::ResultValue::Words(doc(b"Looks right\nsecond line"))))
    }

    fn live() -> [c::Task; 3] {
        let goal = goal_delegate(GOAL, GOAL_WORDS, at(NOW_SECONDS - 4 * 60));
        let question = question(QUESTION, ME, at(NOW_SECONDS - 2 * 60));
        let mut milestone = held(MILESTONE, at(NOW_SECONDS - 3600));
        milestone.chip.title = doc(b"Fuzz discovery mode");
        milestone.recipes.as_mut().unwrap().name = b"milestone".as_slice().into();
        [goal, question, milestone]
    }

    fn list_root(
        talk: bool,
        live: &[c::Task],
        ended: Option<&[c::TaskLine]>,
        ways: Option<&[&[u8]]>,
    ) -> (Domain, conversation::Watches) {
        let mut input = input(live, live);
        input.talk = talk;
        input.waiting = true;
        let mut limits = chat_limits();
        limits.client.domain.rows = ENDED_WINDOW;
        let (mut root, watches) = conversation::root_watching(&input, &limits);
        if let Some(rows) = ended {
            ended_rows(&mut root, watches.ended.unwrap(), rows);
        }
        if let Some(offer) = ways {
            let ways = temper_fixtures::client_documents::offered_ways(PROJECT, offer);
            take_up(
                &mut root,
                Up::FamilyDelivered {
                    watch: watches.ways.unwrap(),
                    record: jig_client::Family {
                        family: wire::FORGE,
                        version: wire::CLIENT_VERSION,
                        bytes: wire::ways_panel(&ways),
                    },
                    digest: [0; 32],
                },
            );
        }
        (root, watches)
    }

    fn sized_view(root: &Domain, columns: u16, rows: u16) -> (Tui, View) {
        let mut tui = Tui::new(f::ADDRESS);
        tui.step(Told::Size { columns });
        tui.step(Told::Body { rows });
        let mut view = super::super::chat::view();
        redraw(&mut view, &tui, root);
        (tui, view)
    }

    fn redraw(view: &mut View, tui: &Tui, root: &Domain) {
        crate::build(view, tui, root, at(NOW_SECONDS), &mut Queue::uncapped());
    }

    fn pick(view: &mut View, tui: &mut Tui, root: &Domain, arrow: Arrow) {
        let Some(Event::Waiting { pick }) = crate::arrow(view, arrow) else { panic!("a list key: {arrow:?}") };
        tui.step(Told::Waiting { pick });
        redraw(view, tui, root);
    }

    fn standing(root: &Domain, size: Size, body: u16) -> (Tui, View) {
        let (mut tui, mut view) = sized_view(root, size.columns, body);
        pick(&mut view, &mut tui, root, Arrow::EnterList);
        (tui, view)
    }

    fn act(root: &mut Domain, act: d::pages::Act) {
        chat_event(root, d::Event::Act { action: d::Action::Pages(act) });
    }

    fn box_value(view: &View) -> (&[u8], Option<u64>) {
        let node = view.tree().find(view.box_node().unwrap()).unwrap();
        (&node.value.as_ref().unwrap().text, node.focus)
    }

    fn shown(view: &View, size: Size) -> Box<[u8]> {
        frame(view, size).0.text()
    }

    fn pending(child: &c::Task) -> (Domain, conversation::Watches) {
        let mut input = input(core::slice::from_ref(child), &[]);
        input.waiting = true;
        input.delegate_pending = Some(child.chip.task);
        conversation::root_watching(&input, &chat_limits())
    }

    #[test]
    fn a_waiting_row_names_its_delegate_when_the_document_arrives() {
        let child = goal_delegate(GOAL, GOAL_TITLE, at(NOW_SECONDS - 2 * 60));
        let (mut root, watches) = pending(&child);
        let (mut tui, mut view) = sized_view(&root, TALL.columns, BODY);
        assert_eq!(row_and_rule(&shown(&view, TALL)).1, "◷ Waiting on 1");
        for arrow in [Arrow::Up, Arrow::EnterList] {
            assert_eq!(crate::arrow(&view, arrow), None);
        }
        assert!(!crate::offered_own(&root, &tui).contains(&Own::Waiting));

        take_up(
            &mut root,
            Up::Watched {
                watch: watches.delegate.unwrap(),
                event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(child))),
            },
        );
        redraw(&mut view, &tui, &root);
        let printed = shown(&view, TALL);
        let row = row_and_rule(&printed).1;
        assert!(row.starts_with("◷ Waiting on a goal: Check the release notes · Running · 2 min  "));
        assert!(row.ends_with("Ctrl-g or ↑ shows it"));
        pick(&mut view, &mut tui, &root, Arrow::EnterList);
        assert_eq!(tui.waiting_pick().unwrap().task, GOAL);
        assert!(view.waiting_focused());
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the fixture inspects rendered lists and their text")]
    fn a_count_only_row_can_open_the_ended_list() {
        let child = goal_delegate(GOAL, GOAL_TITLE, f::NOW);
        let (mut root, watches) = pending(&child);
        let answered = answer(&question(ANSWER, ME, f::NOW));
        ended_rows(&mut root, watches.ended.unwrap(), &[answered]);
        let (mut tui, mut view) = sized_view(&root, FULL.columns, BODY);
        let printed = shown(&view, FULL);
        let row = row_and_rule(&printed).1;
        assert!(row.starts_with("◷ Waiting on 1  "));
        assert!(row.ends_with("Ctrl-g or ↑ shows it"));
        pick(&mut view, &mut tui, &root, Arrow::EnterList);
        assert_eq!(tui.waiting_pick().unwrap().task, ANSWER);
        let printed = shown(&view, FULL);
        let printed = core::str::from_utf8(&printed).unwrap();
        assert!(printed.contains("Nothing now"));
        assert!(printed.split_once("Ended").unwrap().1.contains("❯ question"));
    }

    #[test]
    fn the_waiting_row_names_a_delegate_before_it_is_listed() {
        let child = goal_delegate(GOAL, GOAL_TITLE, at(NOW_SECONDS - 2 * 60));
        let mut input = input(&[], &[child]);
        input.rows = Box::new([conversation::turn(&[f::delegation_call()])]);
        let root = conversation::root(&input);
        let (_, view) = sized_view(&root, TALL.columns, BODY);
        let printed = shown(&view, TALL);
        assert!(row_and_rule(&printed).1.starts_with("◷ Waiting on a goal: Check the release notes · Running · 2 min"));
    }

    #[test]
    fn up_from_an_empty_box_picks_its_live_delegate() {
        for talk in [false, true] {
            let (root, _) = list_root(talk, &[goal_delegate(GOAL, GOAL_WORDS, f::NOW)], None, None);
            let (_, view) = sized_view(&root, FULL.columns, BODY);
            let conversation = root.pages().chat().unwrap().document;
            let expected = Some(Event::Waiting { pick: Some(WaitingPick { conversation, task: GOAL, index: 0 }) });
            for arrow in [Arrow::Up, Arrow::EnterList] {
                assert_eq!(crate::arrow(&view, arrow), expected, "{arrow:?} on a talk: {talk}");
            }
        }
    }

    #[test]
    fn up_does_not_replace_a_standing_question_list() {
        let delegate = goal_delegate(GOAL, GOAL_WORDS, f::NOW);
        let delegates = core::slice::from_ref(&delegate);
        let mut input = input(delegates, delegates);
        input.question = true;
        let root = conversation::root(&input);
        let (_, view) = sized_view(&root, FULL.columns, BODY);
        let Some(Event::Aside { .. }) = crate::escape(&view) else { panic!("the question must stand") };
        assert_eq!(crate::arrow(&view, Arrow::Up), None);
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the fixture inspects rendered lists and their text")]
    fn chat_and_talk_wait_lists_close_without_editing_the_box() {
        for (talk, close) in [(false, Arrow::EnterList), (false, Arrow::Escape), (true, Arrow::Escape)] {
            let (mut root, _) = list_root(talk, &live(), None, None);
            act(&mut root, d::pages::Act::MessageWords { words: DRAFT.into() });
            let (mut tui, mut view) = sized_view(&root, FULL.columns, BODY);
            assert_eq!(crate::arrow(&view, Arrow::Up), None);
            pick(&mut view, &mut tui, &root, Arrow::EnterList);
            assert_eq!(tui.waiting_pick().unwrap().task, QUESTION);
            assert_eq!(box_value(&view), (DRAFT, None));
            let on = shown(&view, FULL);
            let on = core::str::from_utf8(&on).unwrap();
            assert!(on.contains("❯ question"));
            assert!(on.contains("↑↓ moves · Esc closes"));
            assert!(!on.contains("◷ Waiting on"));
            assert!(!on.lines().any(|line| line.trim() == "Ended"));
            pick(&mut view, &mut tui, &root, close);
            let (value, focus_request) = box_value(&view);
            assert_eq!(value, DRAFT);
            assert!(focus_request.is_some());
            assert!(core::str::from_utf8(&shown(&view, FULL)).unwrap().contains("◷ Waiting on"));
        }
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the fixture inspects rendered lists and their text")]
    fn waiting_is_offered_only_where_a_delegate_can_be_listed() {
        let (plain, _) = f::live(Some(f::me(&[b"Hello"])));
        let mut chat_without = list_root(false, &[], None, None).0;
        let (talk_without, _) = list_root(true, &[], None, None);
        let (chat_with, _) = list_root(false, &live(), None, None);
        let answered = answer(&question(ANSWER, ME, f::NOW));
        let (talk_with, _) = list_root(true, &[], Some(&[answered]), None);
        for (root, offered, up) in [
            (&plain, false, false),
            (&chat_without, false, false),
            (&talk_without, false, false),
            (&chat_with, true, true),
            (&talk_with, true, false),
        ] {
            let (tui, view) = sized_view(root, FULL.columns, BODY);
            assert_eq!(crate::offered_own(root, &tui).contains(&Own::Waiting), offered);
            if root.pages().chat().is_some() {
                assert_eq!(crate::arrow(&view, Arrow::EnterList).is_some(), offered);
                assert_eq!(crate::arrow(&view, Arrow::Up).is_some(), up);
            }
        }
        act(&mut chat_without, d::pages::Act::MessageWords { words: b"/wa".as_slice().into() });
        let (_, view) = sized_view(&chat_without, FULL.columns, BODY);
        assert!(
            !view
                .tree()
                .nodes()
                .iter()
                .any(|node| node.role == Role::MenuItem && node.name.as_deref() == Some(Own::Waiting.name()))
        );
    }

    #[test]
    fn waiting_follows_new_in_both_conversations() {
        for (talk, expected) in [
            (true, &["/new", "/waiting", "/web", "/sign-in", "/theme", "/help", "/quit"][..]),
            (false, &["/new", "/waiting", "/web", "/sign-in", "/theme", "/help", "/quit"][..]),
        ] {
            let (mut root, _) = list_root(talk, &live(), None, None);
            let mut tui = Tui::new(f::ADDRESS);
            tui.step(Told::Front { set_up: false, box_log: Box::default(), site: Box::default() });
            tui.step(Told::Stage { stage: crate::BoxStage::Running, at: f::NOW });
            tui.step(super::super::front::printed_link());
            super::super::commands::assert_list_and_help_order(&mut root, &tui, expected);
        }
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the fixture inspects rendered lists and their text")]
    fn help_and_the_command_menu_name_the_waiting_list() {
        for talk in [false, true] {
            let (mut root, _) = list_root(talk, &live(), None, None);
            act(
                &mut root,
                d::pages::Act::Terminal(d::pages::terminal::Act::Run { command: d::pages::terminal::Command::Help }),
            );
            act(&mut root, d::pages::Act::MessageWords { words: b"/wai".as_slice().into() });
            let (tui, view) = sized_view(&root, FULL.columns, BODY);
            assert_eq!(crate::arrow(&view, Arrow::Up), None);
            let notes = crate::view::foot::read_notes(&root, &tui, view.words());
            assert!(notes.lines.iter().any(|line| line.as_ref() == b"/waiting  What this chat waits on"));
            assert!(notes.lines.iter().any(|line| line.as_ref() == b"Ctrl-g shows what it waits on"));
            let item = view
                .tree()
                .nodes()
                .iter()
                .find(|node| node.role == Role::MenuItem && node.name.as_deref() == Some(Own::Waiting.name()))
                .unwrap();
            assert_eq!(crate::event(&view, item.id, skein_ui::Act::Press), Some(Event::Own { command: Own::Waiting }));
        }
    }

    const LANDING_SINCE_SECONDS: u64 = NOW_SECONDS - 2 * 60;

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the fixture reads frame rows from validated UTF-8")]
    fn the_landing_wait_is_a_live_list_row() {
        let root = landing_chat(at(LANDING_SINCE_SECONDS));
        let (_, view) = standing(&root, FULL, BODY);
        let printed = shown(&view, FULL);
        let mut lines =
            core::str::from_utf8(&printed).unwrap().lines().skip_while(|line| !line.starts_with("Waiting on"));
        let row = lines.nth(1).expect("landing row after its heading");
        assert!(
            row.split_ascii_whitespace().eq(["❯", "offer", "Offer", "1", "to", "land", "landing", "2", "min"]),
            "{row}"
        );
    }

    #[test]
    fn enter_on_the_landing_opens_its_change_task() {
        const CHANGE_PAGE: &[u8] = b"http://127.0.0.1:8367/tasks/812";
        let root = landing_chat(at(LANDING_SINCE_SECONDS));
        let (_, view) = standing(&root, FULL, BODY);
        assert_eq!(crate::arrow(&view, Arrow::Open), Some(Event::Open { address: CHANGE_PAGE.into() }));
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the fixture inspects rendered lists and their text")]
    fn the_waiting_list_aligns_tags_states_results_and_times() {
        let mut child = question(ANSWER, ME, f::NOW);
        child.chip.title = doc(ANSWER_WORDS);
        let answer = answer(&child);
        let mut land = goal_delegate(LAND, b"Merge the patch", f::NOW);
        land.recipes.as_mut().unwrap().name = b"land".as_slice().into();
        let landed = ended(
            &land,
            ENDED_OLDER,
            c::ChipEnding::Done(c::ResultValue::Change {
                kind: 1,
                part: c::Part { connector: wire::FORGE, kind: c::PartKind::Result, key: c::PartKey::Number(LAND) },
                words: doc(b"aabbccddee"),
            }),
        );
        let mut job = goal_delegate(FAILED, b"Check the runner", f::NOW);
        job.recipes.as_mut().unwrap().name = b"review-failure".as_slice().into();
        let failed = ended(&job, ENDED_EARLIEST, c::ChipEnding::Failed(doc(b"Tests failed\nignored detail")));
        let (root, _) = list_root(false, &live(), Some(&[answer, landed, failed]), Some(WAYS));
        let (_, view) = standing(&root, FULL, BODY);
        let printed = shown(&view, FULL);
        let printed = core::str::from_utf8(&printed).unwrap();
        let mut lines = printed.lines().skip_while(|line| !line.starts_with("Waiting on"));
        let rows: [&str; 8] = core::array::from_fn(|_| lines.next().expect("eight waiting lines"));
        assert!(rows[0].ends_with("Enter opens on the web · Esc"));
        assert!(rows[1].starts_with("❯ question        Which run"), "{}", rows[1]);
        assert!(rows[1].contains("waiting on you"));
        assert!(rows[1].ends_with(" 2 min"));
        assert!(rows[2].starts_with("  milestone       Fuzz discovery mode"));
        assert!(rows[2].contains("Held"));
        assert!(rows[2].ends_with(" 1 h"));
        assert!(rows[3].starts_with("  goal            Get the after-landing"));
        assert!(rows[3].contains("Running"));
        assert!(rows[3].ends_with(" 4 min"));
        assert_eq!(rows[4].trim(), "Ended");
        assert!(rows[5].contains("Does this test question look…"), "{}", rows[5]);
        assert!(rows[5].contains("Completed · Looks right"));
        assert!(rows[5].ends_with("14:05"));
        assert!(rows[6].contains("Landed") && rows[6].ends_with("12:41"));
        assert!(rows[7].contains("Failed · Tests failed") && rows[7].ends_with("10:00"));
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the fixture inspects rendered lists and their text")]
    fn the_waiting_tags_use_the_offer_and_fall_back_to_hint() {
        for (ways, goal, land) in [(Some(WAYS), look::WAY_1, look::WAY_2), (None, look::HINT, look::HINT)] {
            let mut child = goal_delegate(LAND, b"Merge the patch", f::NOW);
            child.recipes.as_mut().unwrap().name = b"land".as_slice().into();
            let row = ended(&child, ENDED_OLDER, c::ChipEnding::Done(c::ResultValue::Report(doc(b"Merged"))));
            let (root, _) = list_root(false, &live(), Some(&[row]), ways);
            let (_, view) = standing(&root, FULL, BODY);
            for (name, paint) in
                [(b"goal".as_slice(), goal), (b"land", land), (b"question", look::HINT), (b"milestone", look::HINT)]
            {
                let span = waiting_nodes(&view)
                    .iter()
                    .find(|node| node.role == Role::Text && f::text(view.tree(), node).as_ref() == name)
                    .unwrap();
                assert_eq!(span.styles.as_slice(), &[paint]);
            }
        }
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the fixture inspects rendered lists and their text")]
    fn a_pick_follows_its_task_from_live_to_ended() {
        let live = live();
        let child = &live[0];
        let (mut root, watches) = list_root(false, &live, None, None);
        let (mut tui, mut view) = standing(&root, FULL, BODY);
        pick(&mut view, &mut tui, &root, Arrow::Down);
        pick(&mut view, &mut tui, &root, Arrow::Down);
        let wanted = skein_lib::bytes::copy_of(crate::focus(&view).unwrap());
        let mut parent = root.pages().chat().unwrap().task(root.client()).unwrap().clone();
        parent.delegates = List::from_boxed(parent.delegates.as_slice()[1..].into());
        take_up(
            &mut root,
            Up::Watched {
                watch: watches.task.unwrap(),
                event: c::WatchEvent::Delivered(c::Delivery::Task(Box::new(parent))),
            },
        );
        redraw(&mut view, &tui, &root);
        ended_rows(&mut root, watches.ended.unwrap(), &[answer(child)]);
        redraw(&mut view, &tui, &root);
        let rendered = shown(&view, FULL);
        let rendered = core::str::from_utf8(&rendered).unwrap();
        assert_eq!(crate::focus(&view), Some(wanted.as_ref()));
        assert!(rendered.split_once("Ended").unwrap().1.contains("❯ goal"));
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the fixture inspects rendered lists and their text")]
    fn the_waiting_window_keeps_four_body_rows_and_follows_focus() {
        const ROOM: u16 = 4;
        let finished = [answer(&question(ANSWER, ME, f::NOW))];
        let (root, _) = list_root(false, &live(), Some(&finished), None);
        let size = Size { rows: ROOM + 8, ..FULL };
        let (mut tui, mut view) = standing(&root, size, ROOM + 4);
        for _ in live() {
            pick(&mut view, &mut tui, &root, Arrow::Down);
        }
        assert!(view.waiting_height() <= ROOM);
        assert_eq!(frame(&view, size).1, ROOM + 4 - view.waiting_height());
        assert!(
            core::str::from_utf8(&shown(&view, size))
                .unwrap()
                .lines()
                .any(|line| line.starts_with("❯ question") && line.ends_with("14:05"))
        );
        pick(&mut view, &mut tui, &root, Arrow::Up);
        assert_eq!(tui.waiting_pick().unwrap().task, GOAL);
        pick(&mut view, &mut tui, &root, Arrow::Down);
        pick(&mut view, &mut tui, &root, Arrow::Down);
        assert!(!view.waiting_focused());
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the fixture inspects rendered lists and their text")]
    fn an_ended_only_chat_lists_nothing_now_then_results() {
        let row = answer(&question(ANSWER, ME, f::NOW));
        let (root, _) = list_root(false, &[], Some(&[row]), None);
        let (_, view) = standing(&root, FULL, BODY);
        let printed = shown(&view, FULL);
        let printed = core::str::from_utf8(&printed).unwrap();
        assert!(printed.contains("Nothing now"));
        assert!(printed.split_once("Ended").unwrap().1.contains("❯ question"));
    }

    #[test]
    #[expect(clippy::disallowed_macros, reason = "the golden test embeds its frames")]
    fn the_waiting_list_is_its_goldens() {
        use super::super::goldens::{Golden, check};
        let mut child = question(ANSWER, ME, f::NOW);
        child.chip.title = doc(ANSWER_WORDS);
        let mut milestone = goal_delegate(LAND, b"Fuzz targets for skein's HTTP machines and their syncs", f::NOW);
        milestone.recipes.as_mut().unwrap().name = b"milestone".as_slice().into();
        let complete = ended(&milestone, ENDED_OLDER, c::ChipEnding::Done(c::ResultValue::Report(doc(b""))));
        let (root, _) = list_root(false, &live(), Some(&[answer(&child), complete]), Some(&WAYS[..6]));
        let (_, small) = standing(&root, FULL, BODY);
        let (_, wide) = standing(&root, TALL, TALL.rows - 4);
        for (name, view, size, scheme, want) in [
            (
                "chat-waiting-list-100x30-dark",
                &wide,
                TALL,
                Scheme::Dark,
                include_bytes!("golden/chat-waiting-list-100x30-dark.txt").as_slice(),
            ),
            (
                "chat-waiting-list-80x24-dark",
                &small,
                FULL,
                Scheme::Dark,
                include_bytes!("golden/chat-waiting-list-80x24-dark.txt").as_slice(),
            ),
            (
                "chat-waiting-list-80x24-light",
                &small,
                FULL,
                Scheme::Light,
                include_bytes!("golden/chat-waiting-list-80x24-light.txt").as_slice(),
            ),
        ] {
            check(&[Golden {
                name,
                tree: view.tree(),
                scheme,
                size,
                background: Some(theme::palette(scheme)[0].1),
                focus: focus(),
                want,
            }]);
        }
    }
}
