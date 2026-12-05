use super::fixtures::{
    self as f,
    conversation::{self, Input, goal_delegate, task},
};
use crate::{
    Scheme, Told, Tui, View, look, theme,
    view::waiting::{Form, since, tag_words, waited},
};
use jig_client::contract as c;
use skein_lib::{Duration, List, Queue, Wall};
use skein_ui::Role;
use skein_ui_screen::{Focus, Frame, Size, render};
use temper_client_domain::Domain;
use temper_client_domain::pages::delegation::{Kind, Tag};

const ME: u64 = 73;
const SOMEONE_ELSE: u64 = 9;
const GOAL: Tag<'_> = Tag::Way(b"goal");
const QUESTION: Tag<'_> = Tag::Question { party: ME };

#[test]
fn a_waiting_tag_takes_an_article_for_its_name() {
    for (tag, expected) in [
        (GOAL, b"a goal".as_slice()),
        (Tag::Way(b"milestone"), b"a milestone"),
        (Tag::Contract(Kind::Approval), b"an approval"),
        (Tag::Way(b"Audit"), b"an Audit"),
        (Tag::Task, b"a task"),
    ] {
        assert_eq!(tag_words(tag, None, Form::Row).as_ref(), expected);
    }
}

#[test]
fn a_waiting_question_names_who_is_to_answer() {
    for (me, expected) in
        [(Some(ME), b"your answer".as_slice()), (Some(SOMEONE_ELSE), b"an answer"), (None, b"an answer")]
    {
        assert_eq!(tag_words(QUESTION, me, Form::Row).as_ref(), expected);
    }
}

#[test]
fn a_start_line_calls_it_a_question() {
    assert_eq!(tag_words(QUESTION, Some(ME), Form::Line).as_ref(), b"a question");
}

#[test]
fn a_bare_tag_names_its_kind_without_an_article() {
    for (tag, expected) in [
        (GOAL, b"goal".as_slice()),
        (QUESTION, b"question"),
        (Tag::Contract(Kind::Report), b"report"),
        (Tag::Task, b"task"),
    ] {
        assert_eq!(tag_words(tag, Some(ME), Form::Bare).as_ref(), expected);
    }
}

#[test]
fn a_way_tag_replaces_invalid_utf8() {
    assert_eq!(tag_words(Tag::Way(b"g\xffal"), None, Form::Row).as_ref(), b"a g?al");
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

fn retry(number: u64, made: Wall) -> c::Task {
    let mut task = goal_delegate(number, b"Read the records", made);
    task.chip.phase = c::Phase::BackingOff;
    task.chip.details.phase = c::ChipPhase::Active(c::RunStage::BackingOff { until: at(150) });
    task.chip.details.details.retry =
        Some(c::RetryNotice::Failed { class: c::FailureClass::Temporary, count: 1, allowance: 2, reason: None });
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

#[test]
fn waited_puts_your_question_held_and_failed_first_then_newer_and_lower_number() {
    let root = chat(&[
        goal_delegate(1, b"The oldest running goal", at(8)),
        question(6, SOMEONE_ELSE, at(9)),
        retry(7, at(3)),
        goal_delegate(5, b"Same start, lower number", at(9)),
        held(8, at(2)),
        question(9, ME, at(1)),
    ]);
    let live = waited(&root);
    assert_eq!(live.len(), 6);
    for (index, (task, you)) in
        [(9, true), (8, false), (7, false), (5, false), (6, false), (1, false)].into_iter().enumerate()
    {
        let item = live.get(u32::try_from(index).unwrap()).unwrap();
        assert_eq!((item.task.chip.task, item.you), (task, you));
    }
}

#[test]
fn waited_needs_both_a_live_link_and_a_live_document() {
    let still_listed = goal_delegate(7, b"Already ended", f::NOW);
    let missing = goal_delegate(8, b"No document yet", f::NOW);
    let mut ended = still_listed.clone();
    ended.result = conversation::cancelled_task().result;
    let number = missing.chip.task;
    let mut input = input(&[still_listed, missing], &[ended]);
    input.delegate_pending = Some(number);
    let root = conversation::root(&input);
    assert!(waited(&root).is_empty());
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
        let (said, tick) = since(at(1), at(wall), &words);
        assert_eq!((said.as_ref(), tick), (text, at(next)));
    }
}

const GOAL_TITLE: &[u8] = b"Check the release notes";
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
    assert!(row.ends_with("Ctrl-g shows it"));
    painted(&view, "waiting on you", &[look::CHAT_WAITING]);
}

fn three() -> Domain {
    chat(&[goal_delegate(5, GOAL_TITLE, at(1)), held(6, at(1)), question(7, ME, f::NOW)])
}

#[test]
fn several_delegates_name_the_first_and_count_the_rest_without_state_or_time() {
    let view = build(&three(), TALL.columns, at(123));
    let (frame, _) = frame(&view, TALL);
    let printed = frame.text();
    let row = row_and_rule(&printed).1;
    assert!(row.starts_with("◷ Waiting on 3: your answer, Which run should the fix start from?, and 2 more  "));
    assert!(row.ends_with("Ctrl-g lists them"));
    assert_eq!(view.tick(), None);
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
