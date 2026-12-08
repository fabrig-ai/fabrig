//! The copy pane's states and spans (temper/docs/design/client/tui/pages/copy.md, 10).
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "focused assertions inspect screen cells, and the fixture matches the family's read and watch events"
)]
use super::{Act, CopyChat, Event, Focus, Frame, List, Queue, Size, c, f, look, shown, w, wire};
use crate::{
    Scheme, Told, Tui, View, pane_key,
    tests::goldens::{self, Golden},
};
use jig_client::{Down, Readable, UnlinkedRequest, Up, contract as j};
use skein_lib::{Duration, Token, Wall};
use temper_client_domain::{self as d, pages::chat::document::Mode};

const HOME: Option<(&[u8], Option<&[u8]>)> = Some((b"vsr", Some(b"main")));
// Both review sizes in copy.md, 10.
const HALF: Size = Size { columns: crate::HALVES, rows: 24 };
const WIDE: Size = Size { columns: 110, rows: 32 };
const NARROW: Size = Size { columns: crate::HALVES - 1, ..HALF };
const CHANGE: u64 = 15;
const STORE: &[u8] = b"src/io/store.c";
const URING: &[u8] = b"src/io/uring.c";
const FAULTS: &[u8] = b"tests/integration/uring_faults.c";
const TURN_DIFF: &[u8] = b"--- a/tests/integration/uring_faults.c\n+++ b/tests/integration/uring_faults.c\n@@ -140,1 +140,4 @@\n+static void test_short_write_retried_once(void)\n+{\n+    inject_short_write(1);\n }\n";
const BASE_DIFF: &[u8] = b"--- a/src/io/store.c\n+++ b/src/io/store.c\n@@ -22,2 +22,3 @@\n     pending->bytes = 0;\n-    return 0;\n+    int saved = checkpoint_wal(store);\n+    return saved;\n--- a/src/io/uring.c\n+++ b/src/io/uring.c\n@@ -208,3 +210,3 @@\n     if (cqe->res < 0)\n         return uring_fail(io, op, cqe->res);\n-    return 0;\n+    return retry_short_write_once(io, op);\n";

fn held() -> w::CopyAnswer {
    let mut copy = super::copy();
    copy.offer = None;
    copy.exits.clear();
    copy.base.get_mut(..4).unwrap().copy_from_slice(&[0x7c, 0x1e, 0x2a, 0x00]);
    copy
}

fn in_change(copy: &mut w::CopyAnswer, state: w::CopyState) {
    copy.change = Some(w::CopyChange { task: CHANGE, state: b"landing".as_slice().into(), applying_repair: None });
    copy.state = state;
}

fn counted(path: &[u8], added: u32, removed: u32) -> w::CopyChangedFile {
    file(path, w::CopyLines::Counted(w::CopyLineCounts { added, removed }))
}

fn file(path: &[u8], lines: w::CopyLines) -> w::CopyChangedFile {
    w::CopyChangedFile { path: path.into(), change: w::CopyFileChange::Modified, lines }
}

fn span(copy: &w::CopyAnswer, files: Box<[w::CopyChangedFile]>, diff: &[u8]) -> w::CopyChanges {
    w::CopyChanges {
        from: copy.base,
        to: copy.head,
        files: List::from_boxed(files),
        cut: None,
        diff: diff.into(),
        diff_cut: None,
    }
}

fn base(copy: &w::CopyAnswer) -> w::CopyChanges {
    let diff = skein_lib::bytes::concat(&[BASE_DIFF, TURN_DIFF]);
    span(copy, Box::new([counted(STORE, 18, 12), counted(URING, 41, 9), counted(FAULTS, 37, 0)]), &diff)
}

fn turn(copy: &w::CopyAnswer) -> w::CopyChanges {
    let mut turn = span(copy, Box::new([counted(FAULTS, 37, 0)]), TURN_DIFF);
    turn.from = [3; 32];
    turn
}

fn opened(input: c::Input, copy: w::CopyAnswer, spans: [Option<w::CopyChangesShown>; 2]) -> CopyChat {
    let [base, turn] = spans;
    let mut fixture = c::CopyFixture::new(c::CopyRead::Held(Box::new(copy)), HOME);
    fixture.base = base.map(Box::new);
    fixture.turn = turn.map(Box::new);
    opened_fixture(input, fixture)
}

fn opened_fixture(input: c::Input, fixture: c::CopyFixture) -> CopyChat {
    let limits = c::chat_limits();
    let input = c::Input { copy: Some(fixture), ..input };
    let (root, watches) = c::root_watching(&input, &limits);
    CopyChat { root, watch: watches.copy.unwrap(), tui: Tui::new(f::ADDRESS), limits, changes: input.copy }
}

fn with_spans(copy: w::CopyAnswer, base: w::CopyChanges, turn: w::CopyChanges) -> CopyChat {
    opened(
        c::Input::empty(),
        copy,
        [Some(w::CopyChangesShown::Changes(base)), Some(w::CopyChangesShown::Changes(turn))],
    )
}

fn samples() -> CopyChat {
    let copy = held();
    let spans = (base(&copy), turn(&copy));
    with_spans(copy, spans.0, spans.1)
}

fn select(chat: &mut CopyChat, mode: Mode) {
    let reads = chat.act(Act::Mode { mode });
    answer_changes(chat, reads);
}

fn view(chat: &mut CopyChat, size: Size) -> View {
    chat.tui.step(Told::Size { columns: size.columns });
    let mut view = super::super::chat::view();
    crate::build(&mut view, &chat.tui, &chat.root, f::NOW, &mut Queue::uncapped());
    view
}

fn frame(view: &View, size: Size) -> Frame {
    let mut frame = Frame::new(size);
    skein_ui_screen::render(view.tree(), &crate::theme(Scheme::Dark, None), size, &mut Focus::default(), &mut frame);
    frame
}

fn painted(chat: &mut CopyChat, mode: Mode, size: Size) -> Frame {
    select(chat, mode);
    frame(&view(chat, size), size)
}

#[test]
fn copy_pane_goldens() {
    let mut chat = samples();
    let cases = [
        (
            "copy-pane-folded-80x24-dark",
            Mode::Chat,
            HALF,
            Scheme::Dark,
            include_bytes!("../golden/copy-pane-folded-80x24-dark.txt").as_slice(),
        ),
        (
            "copy-pane-folded-80x24-light",
            Mode::Chat,
            HALF,
            Scheme::Light,
            include_bytes!("../golden/copy-pane-folded-80x24-light.txt").as_slice(),
        ),
        (
            "copy-pane-folded-110x32-dark",
            Mode::Chat,
            WIDE,
            Scheme::Dark,
            include_bytes!("../golden/copy-pane-folded-110x32-dark.txt").as_slice(),
        ),
        (
            "copy-pane-folded-110x32-light",
            Mode::Chat,
            WIDE,
            Scheme::Light,
            include_bytes!("../golden/copy-pane-folded-110x32-light.txt").as_slice(),
        ),
        (
            "copy-pane-half-80x24-dark",
            Mode::Split,
            HALF,
            Scheme::Dark,
            include_bytes!("../golden/copy-pane-half-80x24-dark.txt").as_slice(),
        ),
        (
            "copy-pane-half-80x24-light",
            Mode::Split,
            HALF,
            Scheme::Light,
            include_bytes!("../golden/copy-pane-half-80x24-light.txt").as_slice(),
        ),
        (
            "copy-pane-half-110x32-dark",
            Mode::Split,
            WIDE,
            Scheme::Dark,
            include_bytes!("../golden/copy-pane-half-110x32-dark.txt").as_slice(),
        ),
        (
            "copy-pane-half-110x32-light",
            Mode::Split,
            WIDE,
            Scheme::Light,
            include_bytes!("../golden/copy-pane-half-110x32-light.txt").as_slice(),
        ),
        (
            "copy-pane-all-80x24-dark",
            Mode::Draft,
            HALF,
            Scheme::Dark,
            include_bytes!("../golden/copy-pane-all-80x24-dark.txt").as_slice(),
        ),
        (
            "copy-pane-all-80x24-light",
            Mode::Draft,
            HALF,
            Scheme::Light,
            include_bytes!("../golden/copy-pane-all-80x24-light.txt").as_slice(),
        ),
        (
            "copy-pane-all-110x32-dark",
            Mode::Draft,
            WIDE,
            Scheme::Dark,
            include_bytes!("../golden/copy-pane-all-110x32-dark.txt").as_slice(),
        ),
        (
            "copy-pane-all-110x32-light",
            Mode::Draft,
            WIDE,
            Scheme::Light,
            include_bytes!("../golden/copy-pane-all-110x32-light.txt").as_slice(),
        ),
    ];
    for (name, mode, size, scheme, want) in cases {
        select(&mut chat, mode);
        let view = view(&mut chat, size);
        goldens::check(&[Golden {
            name,
            tree: view.tree(),
            scheme,
            size,
            background: None,
            focus: Focus { follow: mode != Mode::Draft, ..Focus::default() },
            want,
        }]);
    }
}

#[test]
fn a_copy_with_files_still_opens_folded() {
    let view = view(&mut samples(), HALF);
    assert_eq!(view.pane_mode(), Some(Mode::Chat));
}

#[test]
fn ctrl_o_cycles_the_copy_pane_as_drawn() {
    let mut chat = samples();
    for (mode, size, displayed, next) in [
        (Mode::Chat, HALF, Mode::Chat, Mode::Split),
        (Mode::Split, HALF, Mode::Split, Mode::Draft),
        (Mode::Draft, HALF, Mode::Draft, Mode::Chat),
        (Mode::Chat, NARROW, Mode::Chat, Mode::Draft),
        (Mode::Split, NARROW, Mode::Draft, Mode::Chat),
    ] {
        select(&mut chat, mode);
        let view = view(&mut chat, size);
        assert_eq!(view.pane_mode(), Some(displayed));
        assert_eq!(pane_key(&view), Some(Event::Act { act: Act::Mode { mode: next } }));
    }
}

#[test]
fn the_turn_heading_uses_the_working_rows_active_state() {
    let copy = held();
    let spans = [Some(w::CopyChangesShown::Changes(base(&copy))), Some(w::CopyChangesShown::Changes(turn(&copy)))];
    let mut chat = opened(c::Input { working: true, ..c::Input::empty() }, copy, spans);
    let printed = shown(&painted(&mut chat, Mode::Split, WIDE));
    super::in_order(&printed, &["This turn, so far", "+37", "line 140"]);
    assert!(!printed.contains("The last turn"), "{printed}");
}

#[test]
fn files_without_counts_explain_why_they_have_no_diff() {
    let copy = held();
    let former = b"some/long/series/of/directories/that/do/not/fit/in/the/same/row/once/there/is/a/destination/as/well/previous.md";
    let mut renamed = counted(b"docs/io.md", 0, 0);
    renamed.change = w::CopyFileChange::Renamed(w::CopyRenamed { from: former.as_slice().into() });
    let answer = span(
        &copy,
        Box::new([
            file(b"assets/logo.png", w::CopyLines::Binary),
            renamed,
            file(b"tests/data/wal-sample.sql", w::CopyLines::Cut),
        ]),
        b"",
    );
    let turn = turn(&copy);
    let mut chat = with_spans(copy, answer, turn);
    let drawn = shown(&painted(&mut chat, Mode::Draft, WIDE));
    super::in_order(
        &drawn,
        &[
            "assets/logo.png",
            "binary",
            "docs/io.md",
            "moved from previous.md",
            "tests/data/wal-sample.sql",
            "too long to count",
            "assets/logo.png and tests/data/wal-sample.sql have no lines to show here. docs/io.md moved unchanged.",
        ],
    );
}

#[test]
fn the_list_and_diff_report_their_separate_cut_paths() {
    const FILES: u32 = w::CEILINGS.copy_changes_files;
    const SIZE: Size = Size { rows: 80, ..WIDE }; // 64 files plus room for the head, diff, both cut notes and foot.
    let copy = held();
    let mut files = List::with_capacity(FILES);
    for n in 0..FILES {
        files.push(counted(format!("src/file-{n:02}.c").as_bytes(), 1, 0)).unwrap();
    }
    let mut base =
        span(&copy, files.into_boxed(), b"--- a/src/file-00.c\n+++ b/src/file-00.c\n@@ -1,0 +1,1 @@\n+line\n");
    base.files.get_mut(FILES - 1).unwrap().lines = w::CopyLines::Binary;
    base.files.get_mut(1).unwrap().lines = w::CopyLines::Binary;
    base.cut = Some(b"src/file-64.c".as_slice().into());
    base.diff_cut = Some(b"src/file-23.c".as_slice().into());
    let turn = turn(&copy);
    let mut chat = with_spans(copy, base, turn);
    let drawn = shown(&painted(&mut chat, Mode::Draft, SIZE));
    super::in_order(
        &drawn,
        &[
            "more than 64 files changed",
            "The list stops at src/file-64.c: 64 files shown.",
            "src/file-01.c has no lines to show here.",
            "The diff stops in src/file-23.c.",
        ],
    );
    assert!(!drawn.contains("src/file-63.c have no lines") && !drawn.contains("src/file-63.c has no lines"), "{drawn}");
}

#[test]
fn a_long_diff_line_cuts_at_the_last_cell() {
    let copy = held();
    let before = b"--- a/src/io/uring.c\n+++ b/src/io/uring.c\n@@ -9,1 +9,2 @@\n+";
    let long = "界".repeat(usize::from(NARROW.columns));
    let diff = skein_lib::bytes::concat(&[before, long.as_bytes(), b"\n next diff line\n"]);
    let base = span(&copy, Box::new([counted(URING, 1, 0)]), &diff);
    let turn = turn(&copy);
    let mut chat = with_spans(copy, base, turn);
    let frame = painted(&mut chat, Mode::Draft, NARROW);
    let drawn = shown(&frame);
    let mut lines = drawn.lines().skip_while(|line| !line.contains("界"));
    let cut = lines.next().unwrap();
    assert!(cut.ends_with('›'), "{cut:?}");
    assert_eq!(cut.chars().map(|glyph| u16::from(skein_ui_screen::width(glyph))).sum::<u16>(), NARROW.columns);
    assert_eq!(lines.next().map(str::trim), Some("10   next diff line"));
}

fn refused(words: &str) -> w::CopyChangesShown {
    w::CopyChangesShown::Refused(w::CopyChangesRefusal { words: words.as_bytes().into() })
}

fn pane_lines(drawn: &str, mode: Mode) -> Vec<&str> {
    if mode == Mode::Split {
        drawn.lines().filter_map(|line| line.split_once('│').map(|(_, pane)| pane.trim())).collect()
    } else {
        drawn.lines().map(str::trim).collect()
    }
}

const LOADING: &str = "Loading the diff…";

#[test]
fn a_diff_replaces_its_loading_row_without_moving_the_rows_above() {
    for (mode, above, first) in [
        (
            Mode::Split,
            ["", "The last turn                                    +37"],
            "─ tests/integration/uring_faults.c · line 140 ",
        ),
        (Mode::Draft, ["● tests/integration/uring_faults.c   +37", ""], "─ src/io/store.c · line 22 "),
    ] {
        let mut chat = samples(); // Only its folded reads have answered; the fixture strips their diffs.
        let reads = chat.act(Act::Mode { mode });
        let before = view(&mut chat, WIDE);
        assert!(before.tree().nodes().iter().any(|node| {
            node.role == skein_ui::Role::Text
                && node.styles.as_slice() == [look::HINT]
                && f::text(before.tree(), node).as_ref() == LOADING.as_bytes()
        }));
        let drawn = shown(&frame(&before, WIDE));
        let lines = pane_lines(&drawn, mode);
        let row = lines.iter().position(|line| *line == LOADING).unwrap();
        assert!(lines[..row].ends_with(&above), "{drawn}");

        answer_changes(&mut chat, reads);
        let answered = view(&mut chat, WIDE);
        let after = shown(&frame(&answered, WIDE));
        let after_lines = pane_lines(&after, mode);
        assert_eq!(after_lines[..row], lines[..row]);
        assert!(after_lines[row].starts_with(first), "{after}");
        assert!(!after.contains("Loading the diff"), "{after}");
        assert_eq!(answered.tick(), None);
    }
}

#[test]
fn a_diff_loading_before_any_answer_has_its_place_even_without_counts() {
    for (mode, expected) in [
        (Mode::Split, &["The last turn", LOADING][..]),
        (Mode::Draft, &["Its copy of vsr · from main at 7c1e2a0", "", LOADING][..]),
    ] {
        let mut chat = opened(c::Input::empty(), held(), [None, None]);
        chat.act(Act::Mode { mode });
        let drawn = shown(&frame(&view(&mut chat, WIDE), WIDE));
        let lines = pane_lines(&drawn, mode);
        assert!(lines.windows(expected.len()).any(|rows| rows == expected), "{drawn}");
    }
}

#[test]
fn a_held_empty_span_or_refusal_keeps_its_words_while_the_diff_is_read() {
    let copy = held();
    let empty = w::CopyChangesShown::Changes(span(&copy, Box::default(), b""));
    let refusal = "The read was refused.";
    for (mode, index, since, empty_words) in [
        (Mode::Split, 1, w::CopySince::Turn, "The last turn changed no file."),
        (Mode::Draft, 0, w::CopySince::Base, "Nothing changed since main."),
    ] {
        for (answer, words) in [(empty.clone(), empty_words), (refused(refusal), refusal)] {
            let mut spans = [None, None];
            spans[index] = Some(answer);
            let mut chat = opened(c::Input::empty(), copy.clone(), spans);
            chat.act(Act::Mode { mode });
            assert!(chat.root.pages().chat().unwrap().copy_diff_loading(since.clone()));
            let view = view(&mut chat, WIDE);
            let drawn = shown(&frame(&view, WIDE));
            assert!(drawn.contains(words), "{drawn}");
            assert!(!drawn.contains("Loading the diff"), "{drawn}");
            assert_eq!(view.tick(), None);
        }
    }
}

fn at(millis: u64) -> Wall {
    Wall::from_nanos(Duration::from_millis(millis).as_nanos())
}

fn advance(view: &mut View, chat: &CopyChat, millis: u64) -> String {
    crate::build(view, &chat.tui, &chat.root, at(millis), &mut Queue::uncapped());
    shown(&frame(view, WIDE))
}

#[test]
fn a_loading_diff_ticks_at_each_second_from_when_first_drawn() {
    let mut chat = samples();
    chat.act(Act::Mode { mode: Mode::Split });
    chat.tui.step(Told::Size { columns: WIDE.columns });
    let mut view = super::super::chat::view();
    for (now, label, tick) in [
        (250, LOADING, 1_250),
        (1_249, LOADING, 1_250),
        (1_250, "Loading the diff · 1 s", 2_250),
        (7_450, "Loading the diff · 7 s", 8_250),
        (61_250, "Loading the diff · 1 min", 62_250),
    ] {
        let drawn = advance(&mut view, &chat, now);
        assert!(pane_lines(&drawn, Mode::Split).contains(&label), "{drawn}");
        assert_eq!(view.tick(), Some(at(tick)));
    }
}

#[test]
fn loading_times_belong_to_each_span_and_folding_resets_them() {
    let mut chat = samples();
    chat.act(Act::Mode { mode: Mode::Split });
    let mut view = view(&mut chat, WIDE);
    chat.act(Act::Mode { mode: Mode::Draft });
    assert!(advance(&mut view, &chat, 4_000).contains(LOADING));
    assert_eq!(view.tick(), Some(at(5_000)));
    // Return to half while both reads are still pending.
    chat.act(Act::Mode { mode: Mode::Split });
    assert!(advance(&mut view, &chat, 5_000).contains("Loading the diff · 5 s"));
    chat.act(Act::Mode { mode: Mode::Chat });
    assert!(!advance(&mut view, &chat, 6_000).contains("Loading the diff"));
    assert_eq!(view.tick(), None);
    chat.act(Act::Mode { mode: Mode::Split });
    assert!(advance(&mut view, &chat, 8_000).contains(LOADING));
    assert_eq!(view.tick(), Some(at(9_000)));
}

#[test]
fn a_folded_turn_summary_reads_no_diff_until_ctrl_o() {
    let copy = held();
    let mut fixture = c::CopyFixture::new(c::CopyRead::Waiting, HOME);
    fixture.base = Some(Box::new(w::CopyChangesShown::Changes(base(&copy))));
    fixture.turn = Some(Box::new(w::CopyChangesShown::Changes(turn(&copy))));
    let end = j::Activity::RunEnded {
        attempt: c::ATTEMPT,
        end: j::RunEnd::Finished,
        spent: 0,
        bound: None,
        cut: List::with_capacity(0),
    };
    let input = c::Input { rows: Box::new([c::line(1, end)]), ..c::Input::empty() };
    let mut chat = opened_fixture(input, fixture);
    let reads = deliver_copy(&mut chat, &copy);
    let folded: Vec<_> = reads.into_boxed().into_iter().filter_map(changes_read).collect();
    let asked: Vec<_> = folded.iter().map(|(_, read)| (read.since.clone(), read.diff)).collect();
    assert_eq!(asked, [(w::CopySince::Base, false), (w::CopySince::Turn, false)]);
    for (read, request) in folded {
        let shown = chat.changes.as_ref().unwrap().span(request.since.clone()).unwrap();
        chat.up(c::copy_changes_up(read, &request, shown));
    }
    let view = view(&mut chat, WIDE);
    let drawn = shown(&frame(&view, WIDE));
    assert!(drawn.contains("± Changed 1 file: uring_faults.c +37"), "{drawn}");
    assert_eq!(view.pane_mode(), Some(Mode::Chat));
    let Some(Event::Act { act }) = pane_key(&view) else { panic!("Ctrl-o opens the pane") };
    let reads: Vec<_> = chat
        .act(act)
        .into_boxed()
        .into_iter()
        .filter_map(changes_read)
        .map(|(_, read)| (read.since, read.diff))
        .collect();
    assert_eq!(reads, [(w::CopySince::Base, true), (w::CopySince::Turn, true)]);
}

#[test]
fn a_turn_read_ending_without_an_answer_leaves_only_its_heading() {
    for (working, title) in [(false, "The last turn"), (true, "This turn, so far")] {
        let copy = held();
        let spans = [Some(w::CopyChangesShown::Changes(base(&copy))), None];
        let mut chat = opened(c::Input { working, ..c::Input::empty() }, copy, spans);
        let reads = chat.act(Act::Mode { mode: Mode::Split });
        let (read, _) = reads
            .into_boxed()
            .into_iter()
            .filter_map(changes_read)
            .find(|(_, read)| read.since == w::CopySince::Turn)
            .unwrap();
        let result = jig_client::Readout::Jig(j::ReadResult::None(j::ReadNone::Gone));
        chat.up(Up::ReadDone { read, result });
        let drawn = shown(&frame(&view(&mut chat, WIDE), WIDE));
        let pane = pane_lines(&drawn, Mode::Split);
        assert!(pane.windows(2).any(|lines| lines == ["", title]), "{drawn}");
        let title_row = pane.iter().position(|line| *line == title).unwrap();
        assert!(pane.iter().skip(title_row + 1).all(|line| line.is_empty()), "{drawn}");
    }
}

#[test]
fn a_turn_not_known_yet_has_no_heading() {
    let copy = held();
    let spans = [Some(w::CopyChangesShown::Changes(base(&copy))), Some(refused("task 7's last turn is not known yet"))];
    let mut chat = opened(c::Input::empty(), copy, spans);
    let drawn = shown(&painted(&mut chat, Mode::Split, WIDE));
    super::in_order(&drawn, &["src/io/uring.c", "The last turn shows from the next one."]);
    assert!(!drawn.contains("task 7") && !drawn.lines().any(|line| line.ends_with("The last turn")), "{drawn}");
}

#[test]
fn the_base_and_turn_keep_the_engines_refusal_words() {
    let copy = held();
    for (spans, expected) in [
        ([Some(refused("The base read was refused.")), None], ["Its copy of vsr", "The base read was refused."]),
        (
            [Some(w::CopyChangesShown::Changes(base(&copy))), Some(refused("The turn read was refused."))],
            ["The last turn", "The turn read was refused."],
        ),
    ] {
        let mut chat = opened(c::Input::empty(), copy.clone(), spans);
        let drawn = shown(&painted(&mut chat, Mode::Split, WIDE));
        super::in_order(&drawn, &expected);
    }
}

#[test]
fn the_pane_names_the_change_that_is_landing() {
    let mut copy = held();
    in_change(&mut copy, w::CopyState::Landing);
    let spans = (base(&copy), turn(&copy));
    let mut chat = with_spans(copy, spans.0, spans.1);
    let drawn = shown(&painted(&mut chat, Mode::Split, WIDE));
    super::in_order(&drawn, &["Its copy of vsr", "In change T15, landing", "src/io/store.c"]);
}

#[test]
fn a_landed_copy_faints_files_and_drops_turn_marks() {
    let mut copy = held();
    in_change(&mut copy, w::CopyState::Landed);
    let spans = (base(&copy), turn(&copy));
    let mut chat = with_spans(copy, spans.0, spans.1);
    select(&mut chat, Mode::Draft);
    let view = view(&mut chat, WIDE);
    let drawn = shown(&frame(&view, WIDE));
    super::in_order(
        &drawn,
        &["Landed in main as T15. The copy moves onto main at its next turn.", "tests/integration/uring_faults.c"],
    );
    assert!(!drawn.lines().any(|line| line.contains("● tests/")), "{drawn}");
    assert_eq!(f::find(view.tree(), skein_ui::Role::Text, FAULTS).styles.as_slice(), &[look::FAINT]);
}

#[test]
fn replay_conflicts_name_the_paths_branch_and_base() {
    for (paths, expected) in [
        (vec![URING], "Couldn't move onto main: src/io/uring.c conflicts. The copy stays at 7c1e2a0."),
        (
            vec![STORE, URING, b"tests/io.c"],
            "Couldn't move onto main: src/io/store.c, src/io/uring.c and tests/io.c conflict. The copy stays at 7c1e2a0.",
        ),
    ] {
        let mut copy = held();
        copy.conflicts = List::from_boxed(paths.into_iter().map(Into::into).collect());
        let spans = (base(&copy), turn(&copy));
        let mut chat = with_spans(copy, spans.0, spans.1);
        let drawn = shown(&painted(&mut chat, Mode::Draft, WIDE));
        assert!(drawn.split_whitespace().collect::<Vec<_>>().join(" ").contains(expected), "{drawn}");
    }
}

#[test]
fn an_empty_span_says_what_nothing_changed_since() {
    let copy = held();
    let answer = span(&copy, Box::default(), b"");
    let turn = turn(&copy);
    let mut chat = with_spans(copy, answer, turn);
    let drawn = shown(&painted(&mut chat, Mode::Draft, WIDE));
    assert!(drawn.contains("Nothing changed since main."), "{drawn}");
    assert!(!drawn.contains("files changed"), "{drawn}");
}

#[test]
fn the_quiet_line_words_copy_states_and_counts() {
    // 32 columns of status, 4 of spacing, 16 of change and 64 of half-pane hints.
    const FULL_HINTS: Size = Size { columns: 116, ..WIDE };
    // Room for the full pane's scroll hint, but not its fold hint.
    const SCROLL_ONLY: Size = Size { columns: 96, ..HALF };
    let mut copy = held();
    in_change(&mut copy, w::CopyState::Landing);
    let single = span(&copy, Box::new([counted(URING, 1, 0)]), b"");
    let mut cut = base(&copy);
    cut.cut = Some(b"z.c".as_slice().into());
    for (base, mode, size, expect) in [
        (None, Mode::Chat, WIDE, "pane: folded · Ctrl-o opens"),
        (Some(span(&copy, Box::default(), b"")), Mode::Chat, WIDE, "pane: folded · Ctrl-o opens"),
        (Some(single), Mode::Chat, WIDE, "1 file changed · Ctrl-o"),
        (Some(base(&copy)), Mode::Chat, WIDE, "3 files changed · Ctrl-o"),
        (Some(cut), Mode::Chat, WIDE, "more than 3 files changed · Ctrl-o"),
        (
            Some(base(&copy)),
            Mode::Split,
            FULL_HINTS,
            "pane: half · Alt-PgUp PgDn scroll it · Ctrl-o widens · Esc folds",
        ),
        (Some(base(&copy)), Mode::Split, WIDE, "pane: half · Alt-PgUp PgDn scroll it"),
        (Some(base(&copy)), Mode::Split, HALF, "pane: half"),
        (Some(base(&copy)), Mode::Draft, WIDE, "since main · PgUp PgDn scroll · Ctrl-o or Esc folds"),
        (Some(base(&copy)), Mode::Draft, SCROLL_ONLY, "since main · PgUp PgDn scroll"),
    ] {
        let mut chat = opened(c::Input::empty(), copy.clone(), [base.map(w::CopyChangesShown::Changes), None]);
        select(&mut chat, mode);
        let view = view(&mut chat, size);
        let tree = view.tree();
        let right = f::text(tree, f::bottom_halves(tree).1);
        assert_eq!(right.as_ref(), format!("T15 · landing · {expect}").as_bytes());
    }
}

#[test]
fn a_new_head_has_the_newer_base_answer() {
    let mut chat = samples();
    let mut copy = held();
    copy.head = [2; 32];
    let newer = w::CopyChangesShown::Changes(span(&copy, Box::new([counted(b"src/replacement.c", 2, 0)]), b""));
    let requests = deliver_copy(&mut chat, &copy);
    chat.changes.as_mut().unwrap().base = Some(Box::new(newer));
    answer_changes(&mut chat, requests);
    let drawn = shown(&painted(&mut chat, Mode::Split, WIDE));
    super::in_order(&drawn, &["Its copy of vsr", "+2", "1 file changed", "src/replacement.c"]);
    assert!(!drawn.contains("src/io/store.c"), "{drawn}");
}

fn deliver_copy(chat: &mut CopyChat, copy: &w::CopyAnswer) -> Queue<d::Request> {
    c::chat_event_under(
        &mut chat.root,
        d::Event::Client {
            event: jig_client::Event::Up {
                up: Up::FamilyDelivered {
                    watch: chat.watch,
                    record: super::family(w::Record::encode(copy, &w::CEILINGS).unwrap()),
                    digest: [0; 32],
                },
            },
        },
        &chat.limits,
    )
}

fn changes_read(request: d::Request) -> Option<(Token, w::CopyChangesRead)> {
    if let d::Request::Unlinked {
        request: UnlinkedRequest::Down { down: Down::Read { read, what: Readable::Family { record, .. } } },
    } = request
        && let Some(w::Reading { read: w::Read::CopyChanges(request) }) =
            wire::decode_reading(&record.bytes, &w::CEILINGS)
    {
        Some((read, request))
    } else {
        None
    }
}

fn answer_changes(chat: &mut CopyChat, mut requests: Queue<d::Request>) {
    while let Some(request) = requests.pop() {
        if let Some((read, request)) = changes_read(request)
            && let Some(shown) = chat.changes.as_ref().and_then(|fixture| fixture.span(request.since.clone()))
        {
            chat.up(c::copy_changes_up(read, &request, shown));
        }
    }
}

#[test]
fn a_copy_pane_alone_does_not_offer_reply_choices() {
    use jig_client::contract::Block;
    let copy = held();
    let base = w::CopyChangesShown::Changes(base(&copy));
    let input = c::Input {
        rows: Box::new([c::turn(&[Block::Text(c::text(super::super::chat::CHOICES))])]),
        ..c::Input::empty()
    };
    let mut chat = opened(input, copy, [Some(base), None]);
    for mode in [Mode::Split, Mode::Draft] {
        select(&mut chat, mode);
        let view = view(&mut chat, WIDE);
        assert_eq!(view.pane_mode(), Some(mode));
        assert!(view.tree().nodes().iter().all(|node| node.region != Some(look::LIST)));
    }
}

const END_POSITION: u64 = 3; // The fixture holds RunBegan, an assistant turn and RunEnded.
const AFTER_POSITION: u64 = END_POSITION + 1;
const PERSON: u64 = 73;
const EXAMPLE: Size = Size { columns: 100, ..HALF }; // The illustrative row in copy.md, 10.
const ANSWER: &str = "Retried the write.";
const ONE_SUMMARY: &str = "± Changed 1 file: uring.c +41 −9 · Ctrl-o shows it";
const THREE_SUMMARY: &str =
    "± Changed 3 files: store.c +18 −12, uring.c +41 −9, uring_faults.c +37 · Ctrl-o shows them";

fn finished_chat(
    copy: w::CopyAnswer,
    turn: Option<w::CopyChangesShown>,
    end: j::RunEnd,
    after: Option<j::DecodedActivityLine>,
) -> CopyChat {
    let mut rows =
        f::ended_rows(&[c::call(1, b"Edit", b"{}", false), j::Block::Text(c::text(ANSWER.as_bytes()))]).into_vec();
    let mut ending = c::line(
        END_POSITION,
        j::Activity::RunEnded { attempt: c::ATTEMPT, end, spent: 0, bound: None, cut: List::with_capacity(0) },
    );
    ending.source.at = Wall::from_nanos(Duration::from_secs(18).as_nanos());
    rows.push(ending);
    if let Some(after) = after {
        rows.push(after);
    }
    let base = w::CopyChangesShown::Changes(base(&copy));
    let mut chat = opened(c::Input { rows: rows.into_boxed_slice(), ..c::Input::empty() }, copy, [Some(base), turn]);
    chat.tui.step(Told::Following { end: true });
    chat
}

fn summarized(copy: w::CopyAnswer, changes: w::CopyChanges) -> CopyChat {
    finished_chat(copy, Some(w::CopyChangesShown::Changes(changes)), j::RunEnd::Finished, None)
}

fn summary_line(frame: &str) -> Option<&str> {
    frame.lines().map(str::trim).find(|line| line.starts_with('±'))
}

fn one_file(copy: &w::CopyAnswer) -> w::CopyChanges {
    span(copy, Box::new([counted(URING, 41, 9)]), b"")
}

fn seven_files(copy: &w::CopyAnswer) -> w::CopyChanges {
    span(
        copy,
        Box::new([
            counted(b"a.c", 900, 100),
            counted(b"b.c", 12, 40),
            counted(b"c.c", 0, 0),
            counted(b"d.c", 0, 0),
            counted(b"e.c", 0, 0),
            counted(b"f.c", 0, 0),
            counted(b"g.c", 0, 0),
        ]),
        b"",
    )
}

#[test]
fn a_turn_summary_names_or_sums_its_files() {
    let copy = held();
    let mut cut = base(&copy);
    cut.cut = Some(b"tests/next.c".as_slice().into());
    let binary = span(&copy, Box::new([file(b"assets/logo.png", w::CopyLines::Binary)]), b"");
    for (changes, want) in [
        (one_file(&copy), ONE_SUMMARY),
        (base(&copy), THREE_SUMMARY),
        (seven_files(&copy), "± Changed 7 files +912 −140 · Ctrl-o shows them"),
        (cut, "± Changed more than 3 files: store.c +18 −12, uring.c +41 −9, uring_faults.c +37 · Ctrl-o shows them"),
        (binary, "± Changed 1 file: logo.png · Ctrl-o shows it"),
    ] {
        let mut chat = summarized(copy.clone(), changes);
        let frame = shown(&frame(&view(&mut chat, WIDE), WIDE));
        assert_eq!(summary_line(&frame), Some(want), "{frame}");
    }
}

#[test]
fn a_narrow_summary_drops_names_then_the_key_hint() {
    // These rooms fit one name and the hint, only the totals and hint,
    // only the totals, or a clipped heading with no room for counts.
    const ONE_NAME: u16 = 62;
    const JUST_TOTALS_AND_HINT: u16 = 48;
    const JUST_TOTALS: u16 = 38;
    const CLIP: u16 = 16;
    let copy = held();
    let changes = base(&copy);
    let mut chat = summarized(copy, changes);
    for (columns, want) in [
        (ONE_NAME, "± Changed 3 files: store.c +18 −12 … · Ctrl-o shows them"),
        (JUST_TOTALS_AND_HINT, "± Changed 3 files +96 −21 · Ctrl-o shows them"),
        (JUST_TOTALS, "± Changed 3 files +96 −21"),
        (CLIP, "± Changed 3 file"),
    ] {
        let size = Size { columns, ..WIDE };
        let frame = shown(&frame(&view(&mut chat, size), size));
        assert_eq!(summary_line(&frame), Some(want), "{frame}");
    }
}

#[test]
fn a_turn_summary_stands_just_before_the_run_ending() {
    let copy = held();
    for (end, line) in [(j::RunEnd::Finished, "Worked for"), (j::RunEnd::Cancelled, "Stopped")] {
        let changes = w::CopyChangesShown::Changes(one_file(&copy));
        let mut chat = finished_chat(copy.clone(), Some(changes), end, None);
        let frame = shown(&frame(&view(&mut chat, WIDE), WIDE));
        let rows: Vec<_> = frame.lines().map(str::trim).collect();
        assert!(
            rows.windows(5).any(|lines| {
                lines[0].ends_with(ANSWER)
                    && lines[1].is_empty()
                    && lines[2] == ONE_SUMMARY
                    && lines[3].is_empty()
                    && lines[4].contains(line)
            }),
            "{frame}"
        );
    }
}

#[test]
fn a_turn_without_files_has_no_summary_row() {
    let copy = held();
    let empty = w::CopyChangesShown::Changes(span(&copy, Box::default(), b""));
    for answer in [None, Some(empty), Some(refused("The turn read was refused."))] {
        let mut chat = finished_chat(copy.clone(), answer, j::RunEnd::Finished, None);
        let frame = shown(&frame(&view(&mut chat, WIDE), WIDE));
        assert_eq!(summary_line(&frame), None, "{frame}");
    }
}

#[test]
fn a_followed_summary_hides_the_hint_until_new_words() {
    const HIDDEN: &str = "T15 · landing · Ctrl-t shows every call";
    let mut copy = held();
    in_change(&mut copy, w::CopyState::Landing);
    let words = c::line(
        AFTER_POSITION,
        j::Activity::Words {
            message: AFTER_POSITION,
            by: j::Requester::Person(PERSON),
            kind: j::MessageKind::Words,
            words: c::text(b"Check the other path."),
        },
    );
    let news = c::heard(AFTER_POSITION, c::DELEGATE, b"The follow-up check passed.");
    for (after, want) in [
        (None, HIDDEN),
        (Some(news), HIDDEN),
        (Some(words), "T15 · landing · 3 files changed · Ctrl-o · Ctrl-t shows every call"),
    ] {
        let answer = w::CopyChangesShown::Changes(one_file(&copy));
        let mut chat = finished_chat(copy.clone(), Some(answer), j::RunEnd::Finished, after);
        let view = view(&mut chat, WIDE);
        assert_eq!(f::text(view.tree(), f::bottom_halves(view.tree()).1).as_ref(), want.as_bytes());
    }
}

#[test]
fn copy_turn_goldens() {
    let copy = held();
    let example = span(
        &copy,
        Box::new([counted(b"docs/chat-files.md", 322, 310), counted(b"docs/chat-files.status.md", 4, 4)]),
        b"",
    );
    let one = one_file(&copy);
    for (name, size, scheme, changes, want) in [
        (
            "copy-turn-100x24-dark",
            EXAMPLE,
            Scheme::Dark,
            &example,
            include_bytes!("../golden/copy-turn-100x24-dark.txt").as_slice(),
        ),
        (
            "copy-turn-80x24-dark",
            HALF,
            Scheme::Dark,
            &one,
            include_bytes!("../golden/copy-turn-80x24-dark.txt").as_slice(),
        ),
        (
            "copy-turn-80x24-light",
            HALF,
            Scheme::Light,
            &one,
            include_bytes!("../golden/copy-turn-80x24-light.txt").as_slice(),
        ),
    ] {
        let mut chat = summarized(copy.clone(), changes.clone());
        let view = view(&mut chat, size);
        goldens::check(&[Golden {
            name,
            tree: view.tree(),
            scheme,
            size,
            background: None,
            focus: Focus { follow: true, ..Focus::default() },
            want,
        }]);
    }
}

const HANDED_NAME: &[u8] = b"notes.txt";
const HANDED_NUMBER: u64 = 4;
const OLDER_HANDED: u64 = HANDED_NUMBER - 1;
const SENT_NUMBER: u64 = 2;

fn handed(number: u64, size: u32) -> w::HandedFileLine {
    w::HandedFileLine { number, name: HANDED_NAME.into(), size, sha256: [0; 32], run: c::ATTEMPT, at: 0 }
}

fn held_with_handed() -> w::CopyAnswer {
    w::CopyAnswer {
        handed_files: List::from_boxed(Box::new([handed(HANDED_NUMBER, 8), handed(OLDER_HANDED, 1)])),
        ..held()
    }
}

#[test]
fn a_reply_labels_each_handed_file_and_seen_evictions() {
    const LATER_REPLY: &str = "A different run's reply.";
    const LATER_ATTEMPT: u64 = c::ATTEMPT + 1;
    const LATER_POSITION: u64 = END_POSITION + 1;
    let mut later = c::turn(&[j::Block::Text(c::text(LATER_REPLY.as_bytes()))]);
    later.source.position = LATER_POSITION;
    later.source.line = j::Activity::Turn { reply: LATER_POSITION, attempt: LATER_ATTEMPT, turn: 1, read: None };
    later.decoded.as_mut().expect("decoded reply fixture").name.attempt = LATER_ATTEMPT;
    let mut copy = held_with_handed();
    let mut chat = finished_chat(copy.clone(), None, j::RunEnd::Finished, Some(later));
    let mut view = view(&mut chat, WIDE);
    let initial = shown(&frame(&view, WIDE));
    copy.handed_files = List::from_boxed(Box::new([handed(HANDED_NUMBER, 8)]));
    deliver_copy(&mut chat, &copy);
    crate::build(&mut view, &chat.tui, &chat.root, f::NOW, &mut Queue::uncapped());
    let evicted = shown(&frame(&view, WIDE));
    for (drawn, older) in [(initial, "/files to save"), (evicted, "no longer kept")] {
        super::in_order(
            &drawn,
            &[
                ANSWER,
                "File from chat: notes.txt · 8 bytes — /files to save",
                &format!("File from chat: notes.txt · 1 byte — {older}"),
                LATER_REPLY,
            ],
        );
        assert!(!drawn.contains("Files from chat"), "an arrival must not open the pane: {drawn}");
    }
}

#[test]
fn a_sent_file_is_for_this_chat_not_permanent() {
    let mut copy = held();
    copy.sent_files = List::from_boxed(Box::new([w::SentFileLine {
        number: SENT_NUMBER,
        name: b"input.txt".as_slice().into(),
        size: 12,
        sha256: [0; 32],
        at: 0,
        state: w::SentFileState::Sent(w::SentReached { run: c::ATTEMPT }),
    }]));
    let mut chat = finished_chat(copy, None, j::RunEnd::Finished, None);
    let drawn = shown(&frame(&view(&mut chat, WIDE), WIDE));
    super::in_order(&drawn, &["File sent: input.txt · 12 bytes — for this chat to look at; may be lost", ANSWER]);
}

#[test]
fn the_files_pane_lists_equal_names_newest_number_first() {
    let mut chat = finished_chat(held_with_handed(), None, j::RunEnd::Finished, None);
    chat.tui.step(Told::FileInput { input: Some(crate::FileInput::Downloads { selected: Some(HANDED_NUMBER) }) });
    let view = view(&mut chat, WIDE);
    let drawn = shown(&frame(&view, WIDE));
    super::in_order(
        &drawn,
        &[
            "Files from chat",
            "❯ #4  notes.txt · 8 bytes",
            "#3  notes.txt · 1 byte",
            "↑ ↓ select · Enter saves · Esc returns to chat",
        ],
    );
    assert!(!drawn.contains(ANSWER) && !drawn.contains("No longer kept"), "{drawn}");
}
