//! The conversation and working row in thinking.md, 1–2.
use super::*;
use skein_ui_screen::{Focus, Size};

const MOCK: Size = Size { columns: 100, rows: 24 };
const ASK: &[u8] = b"I don't see your offer";
const MADE_MS: u64 = 750;
// 22 s after the request, in the second frame of the working star.
const NOW_MS: u64 = 22_950;
const MOCK_SUMMARY: &str = "**Checking the saved work**\n\nThe run parked before delivering, so the offer was never made.\nI need to see whether the tree holds the last edits and finish the brief's tests\n**Checking the brief's exit tests**";
const WORKING: &str = "✶ Checking the brief's exit tests · 22 s · Esc stops it";
const DEFAULT_WORKING: &str = "✶ Working · 22 s · Esc stops it";
const SHELL: &[u8] = b"Bash";

fn summary(words: &str) -> c::Block {
    c::Block::Thinking(text(words.as_bytes()))
}

fn tui(columns: u16, show_thinking: bool, calls: bool) -> Tui {
    let mut tui = Tui::new(f::ADDRESS);
    tui.step(Told::Size { columns });
    if show_thinking {
        tui.step(Told::Thinking { shown: true });
    }
    if calls {
        tui.step(Told::Calls);
    }
    tui
}

fn active(rows: Box<[c::DecodedActivityLine]>) -> Domain {
    let mut task = working_task();
    task.made = wall_ms(MADE_MS);
    task.chip.title = c::DocumentText::complete(text(ASK));
    task.spec.specification.words = c::DocumentText::complete(text(ASK));
    root(&Input { task: Some(Box::new(task)), rows, working: true, ..Input::empty() })
}

fn mock_d() -> Domain {
    active(Box::new([turn(&[summary(MOCK_SUMMARY), call(1, SHELL, b"ls", false), call(2, SHELL, b"pwd", false)])]))
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the frame is compared with a checked-in golden")]
fn the_thinking_preview_is_its_mock_d_golden() {
    let mut view = view();
    crate::build(&mut view, &tui(MOCK.columns, true, false), &mock_d(), wall_ms(NOW_MS), &mut Queue::uncapped());
    goldens::check(&[goldens::Golden {
        name: "chat-thinking-100x24-dark",
        tree: view.tree(),
        scheme: Scheme::Dark,
        background: Some(crate::theme::palette(Scheme::Dark)[0].1),
        size: MOCK,
        focus: Focus { follow: true, ..Focus::default() },
        want: include_bytes!("../golden/chat-thinking-100x24-dark.txt"),
    }]);
}

#[test]
fn the_preview_counts_wrapped_rows_not_source_lines() {
    const SIZE: Size = Size { columns: 44, ..MOCK };
    const WRAPS: &str = "**Check**\n\nOne two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty";
    let root = root(&Input { rows: Box::new([turn(&[summary(WRAPS)])]), ..Input::empty() });
    let frame = run_frame_at(&mut view(), &tui(SIZE.columns, true, false), &root, wall_ms(NOW_MS), SIZE).text();
    frame_rows(
        &frame,
        "∴ Check",
        &["∴ Check", "  One two three four five six seven eight", "  nine ten eleven… Ctrl-t shows it whole", ""],
    );
}

#[test]
fn ctrl_t_shows_the_whole_summary_whatever_config_says() {
    let root = mock_d();
    for thinking in [false, true] {
        let printed =
            run_frame_at(&mut view(), &tui(MOCK.columns, thinking, true), &root, wall_ms(NOW_MS), MOCK).text();
        frame_rows(
            &printed,
            "∴ Checking the saved work",
            &[
                "∴ Checking the saved work",
                "  The run parked before delivering, so the offer was never made.",
                "  I need to see whether the tree holds the last edits and finish the brief's tests",
                "  Checking the brief's exit tests",
                "",
            ],
        );
    }
}

#[test]
fn thinking_is_hidden_by_default_even_while_working() {
    let printed = run_frame_at(&mut view(), &tui(MOCK.columns, false, false), &mock_d(), wall_ms(NOW_MS), MOCK).text();
    let (body, _, _) = foot_rows(&printed);
    assert!(!body.contains('∴'), "{body}");
    assert_eq!(frame_row(&printed, "✶ ").1, DEFAULT_WORKING);
}

#[test]
fn each_summary_stands_before_its_own_turns_calls() {
    let root = root(&Input {
        rows: Box::new([
            timed_words(1, SAID_MS, b"Check the tree."),
            // Even before both calls are folded, the second summary is a fence.
            timed_reply(2, SAID_MS, 1, &[summary("A"), call(1, SHELL, b"ls", false)]),
            timed_reply(3, SAID_MS, 2, &[summary("B"), call(2, SHELL, b"pwd", false)]),
            timed_reply(4, SAID_MS, 3, &[c::Block::Text(text(b"The tree is clean."))]),
        ]),
        ..Input::empty()
    });
    let printed = run_frame_at(&mut view(), &tui(MOCK.columns, true, false), &root, wall_ms(NOW_MS), MOCK).text();
    frame_rows(
        &printed,
        "❯ Check the tree.",
        &[
            "❯ Check the tree.",
            "",
            "∴ A",
            "",
            "▸ Ran 1 command",
            "",
            "∴ B",
            "",
            "▸ Ran 1 command",
            "",
            "✦ The tree is clean.",
        ],
    );
}

#[test]
fn a_talk_places_thinking_before_the_roles_words() {
    let root = f::talk_root("open", &[summary("Consider the rule.")]);
    let printed = run_frame(&mut view(), &tui(RUN_FRAME.columns, true, false), &root, f::NOW).text();
    frame_rows(
        &printed,
        "❯ Fine. From now on, port likely() and unlikely() as plain conditions.",
        &[
            "❯ Fine. From now on, port likely() and unlikely() as plain conditions.",
            "",
            "∴ Consider the rule.",
            "",
            "✦ That's a rule for every port. Add it to my rules?",
        ],
    );
}

#[test]
fn working_uses_the_latest_summary_in_this_run() {
    const FIRST: &str = "**Old heading**";
    const NO_HEADING: &str = "First line wins\nNot a heading **or this**";
    let cases: [(&[c::DecodedActivityLine], &str); 4] = [
        (&[turn(&[summary(MOCK_SUMMARY)])], WORKING),
        (
            &[
                turn(&[summary(FIRST)]),
                timed_reply(2, MADE_MS, 2, &[summary(NO_HEADING)]),
                timed_reply(3, MADE_MS, 3, &[call(1, SHELL, b"ls", false)]),
            ],
            "✶ First line wins · 22 s · Esc stops it",
        ),
        (
            &[
                turn(&[summary(FIRST)]),
                line(2, c::Activity::RunBegan { attempt: ATTEMPT, why: c::RunWhy::Ready, resumed: true, fresh: None }),
            ],
            DEFAULT_WORKING,
        ),
        (&[turn(&[call(1, SHELL, b"ls", false)])], DEFAULT_WORKING),
    ];
    for (rows, expected) in cases {
        let root = active(rows.into());
        let printed = run_frame_at(&mut view(), &tui(MOCK.columns, true, false), &root, wall_ms(NOW_MS), MOCK).text();
        assert_eq!(frame_row(&printed, "✶ ").1, expected);
    }
}

#[test]
fn a_working_heading_gives_up_hint_then_time_then_words() {
    const HEADING: &str = "**Check saved work and the last brief tests**";
    let root = active(Box::new([turn(&[summary(HEADING)])]));
    for (columns, expected) in [
        (56, "✶ Check saved work and the last brief tests · 22 s"),
        (45, "✶ Check saved work and the last brief tests"),
        (33, "✶ Check saved work and the last…"),
    ] {
        let size = Size { columns, ..MOCK };
        let printed = run_frame_at(&mut view(), &tui(columns, true, false), &root, wall_ms(NOW_MS), size).text();
        assert_eq!(frame_row(&printed, "✶ ").1, expected);
    }
}
