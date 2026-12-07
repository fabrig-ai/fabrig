//! Kept process output on the command line (temper/docs/design/client/ctl/tools-reads.md, 1).
use super::super::fixtures::{self as f, Harness};
use crate::{jig::Printed, root::CallStyle};
use jig_client::{contract as c, output};
use skein_lib::{List, Wall};

const TASK: u64 = 41;
const LABEL: &[u8] = b"hook `.temper/hooks/close`";
const STARTED: Wall = Wall::EPOCH;
const READ: &[&str] = &["task", "output", "41"];
const SMALL: u32 = 760;
const END: c::OutputEnd = c::OutputEnd {
    ending: c::OutputEnding::Exited { code: 0 },
    ended: Wall::from_nanos(3_000_000_000),
    read: 20,
    dropped: 0,
};
const EXPECTED: &str = "process 1.1: hook `.temper/hooks/close` · exit 0 · 3 s\nprocess 1.1 output:\nout| built\nerr| warning: slow\nEnded: exit 0 after 3 s.\nno more\n";

#[test]
fn ended_job_prints_process_and_both_pipes_in_order() {
    let answer = read(READ, c::Phase::Done, Some(END), &[&ended_job()], None);
    assert_eq!(printed(&answer), EXPECTED);
}

#[test]
fn mixed_line_marks_the_pipe_that_continues_it() {
    let records = [
        chunk(0, &[(c::OutputPipe::Stdout, b"a"), (c::OutputPipe::Stderr, b"b"), (c::OutputPipe::Stdout, b"c\n")]),
        end(4),
    ];
    let answer = read(READ, c::Phase::Done, Some(END), &[&records], None);
    assert!(printed(&answer).contains("\nout| a\nerr+ b\nout+ c\n"));
}

#[test]
fn a_gap_counts_lost_bytes_and_escapes_do_not_reach_the_terminal() {
    let records = [
        chunk(0, &[(c::OutputPipe::Stdout, b"\x1b\n")]),
        c::OutputRecord { at: 2, part: c::OutputPart::Gap(c::OutputGap { bytes: 1_234 }) },
        end(1_236),
    ];
    let answer = read(READ, c::Phase::Done, Some(END), &[&records], None);
    assert!(printed(&answer).contains("\nout| \\u{1b}\n1,234 bytes not kept here.\n"));
    assert!(!answer.stdout.contains(&0x1b));
}

#[test]
fn read_on_replays_whole_lines_and_the_earlier_pipe_prefix() {
    use c::OutputPipe::{Stderr, Stdout};
    let first = fixture_line(b'a', 120);
    let second = fixture_line(b'b', 120);
    let third = [b'c'; 79];
    let fourth = fixture_line(b'd', 120);
    let fifth = fixture_line(b'e', 120);
    let first_page =
        [chunk(0, &[(Stdout, &first), (Stdout, &second), (Stderr, &third), (Stdout, b"\xc3"), (Stderr, b"\n")])];
    let second_page = [chunk(323, &[(Stdout, b"\xa9\n"), (Stdout, &fourth), (Stdout, &fifth)]), end(567)];
    let pages = [first_page.as_slice(), second_page.as_slice()];
    let mut answer = read(READ, c::Phase::Done, Some(END), &pages, Some(SMALL));
    let mut rendered = List::uncapped();
    for next in [
        "task output 41 --process 1.1 --from 121",
        "task output 41 --process 1.1 --from 323",
        "task output 41 --process 1.1 --after 01 --from 446",
    ] {
        keep_lines(&answer, &mut rendered);
        assert_eq!(read_on(&answer), next);
        answer = follow(next, &pages, END);
    }
    keep_lines(&answer, &mut rendered);
    assert!(printed(&answer).ends_with("no more\n"));
    let [previous] = first_page;
    let [last, end] = second_page;
    let all = [previous, last, end];
    let mut expected = List::uncapped();
    for line in output::lines(&all) {
        let output::Line::Text { runs, .. } = line else { continue };
        let [run] = runs.as_ref() else { panic!("one pipe per decoded fixture line") };
        expected.push(run.text.clone()).expect("whole decoded fixture");
    }
    assert_eq!(rendered, expected);
    assert_eq!(rendered.get(3).expect("cross-page character").as_ref(), "é".as_bytes());
}

#[test]
fn a_line_longer_than_the_page_is_cut_without_splitting_a_character() {
    let mut text = [0; 803];
    let (pairs, _) = text.as_chunks_mut::<2>();
    for pair in pairs {
        *pair = [0xc3, 0xa9];
    }
    *text.last_mut().expect("line feed slot") = b'\n';
    let page = [chunk(0, &[(c::OutputPipe::Stdout, &text), (c::OutputPipe::Stdout, b"tail\n")]), end(808)];
    let pages = [page.as_slice()];
    let answer = read(READ, c::Phase::Done, Some(END), &pages, Some(SMALL));
    let body = printed(&answer);
    assert!(body.contains("\nout| é"));
    assert!(body.contains("\nrest of the line not shown\n"));
    assert!(!body.contains("tail"));
    assert_eq!(read_on(&answer), "task output 41 --process 1.1 --from 803");
    let next = follow(read_on(&answer), &pages, END);
    assert_eq!(printed(&next), "process 1.1 output from byte 803:\nout| tail\nEnded: exit 0 after 3 s.\nno more\n");
}

#[test]
fn the_running_process_holds_its_unterminated_tail_for_the_next_read() {
    let records = [chunk(0, &[(c::OutputPipe::Stdout, b"built\nhalf"), (c::OutputPipe::Stderr, b" a line")])];
    let answer = read(READ, c::Phase::Running, None, &[&records], None);
    let body = printed(&answer);
    assert!(body.starts_with("process 1.1: hook `.temper/hooks/close` · running since "));
    assert!(body.contains("\nout| built\n"));
    assert!(!body.contains("half"));
    assert_eq!(read_on(&answer), "task output 41 --process 1.1 --from 6");
}

#[test]
fn gone_empty_and_unknown_output_keep_their_distinct_words() {
    for (phase, expected) in
        [(c::Phase::Running, "no output yet\nno more\n"), (c::Phase::Done, "no output was kept\nno more\n")]
    {
        let (mut root, call) = begin(READ, phase, None);
        root.serve(call, processes(&[], false, None));
        assert_eq!(printed(&root.answer(call).expect("empty output")), expected);
    }
    for gone_in_list in [true, false] {
        let (mut root, call) = begin(READ, c::Phase::Done, None);
        root.serve(call, processes(&[place(Some(END))], gone_in_list, None));
        if !gone_in_list {
            root.serve(call, c::ReadResult::None(c::ReadNone::Gone));
        }
        assert_eq!(
            printed(&root.answer(call).expect("gone output")),
            "process 1.1: hook `.temper/hooks/close` · exit 0 · 3 s\nits output was dropped with its turns\nno more\n"
        );
    }
    for why in [c::ReadNone::Unknown, c::ReadNone::Malformed] {
        let argv = ["task", "output", "41", "--process", "1.2", "--after", "01"];
        let (mut root, call) = begin(&argv, c::Phase::Done, None);
        root.serve(call, processes(&[place(Some(END))], false, None));
        let (_, what) = root.reads.get(&call).expect("engine checks the requested process and cursor");
        assert_eq!(
            *what,
            c::Read::Output { task: TASK, attempt: 1, process: 2, from: c::OutputFrom::After(cursor(1)) }
        );
        root.serve(call, c::ReadResult::None(why));
        let refused = root.answer(call).expect("read refusal");
        let normal = f::read_answer(&["task", "show", "41"], c::ReadResult::None(why));
        assert_eq!((refused.status, refused.stderr), (normal.status, normal.stderr));
    }
    let refused = c::ReadResult::None(c::ReadNone::Unknown);
    let unknown = f::read_answer(READ, refused.clone());
    let task = f::read_answer(&["task", "show", "41"], refused);
    assert_eq!(unknown.status, 2);
    assert_eq!(unknown.stderr, task.stderr);
}

#[test]
fn output_json_carries_process_places_and_located_lines() {
    let argv = ["task", "output", "41", "--json"];
    let records = [
        chunk(0, &[(c::OutputPipe::Stdout, b"a"), (c::OutputPipe::Stderr, b"b\n")]),
        c::OutputRecord { at: 3, part: c::OutputPart::Gap(c::OutputGap { bytes: 17 }) },
        end(20),
    ];
    let answer = read(&argv, c::Phase::Done, Some(END), &[&records], None);
    assert_eq!(
        printed(&answer).trim_end(),
        concat!(
            r#"{"task":41,"processes":[{"attempt":1,"process":1,"label":"hook `.temper/hooks/close`","started":0,"length":20,"gaps":0,"end":{"ending":{"exited":{"code":0}},"ended":3000000000,"read":20,"dropped":0}}],"#,
            r#""output":[{"attempt":1,"process":1,"from":0,"lines":[{"at":0,"runs":[{"pipe":"stdout","text":"a"},{"pipe":"stderr","text":"b"}]},{"at":3,"gap":17},{"at":20,"end":{"exited":{"code":0}}}]}],"dropped":false,"read_on":null}"#
        )
    );
}

#[test]
fn task_show_only_reads_output_when_asked_and_appends_the_first_page() {
    let plain = f::read_answer(&["task", "show", "41"], task(c::Phase::Done));
    let show = ["task", "show", "41", "--output"];
    let answer = read(&show, c::Phase::Done, Some(END), &[&ended_job()], None);
    assert_eq!(printed(&answer).strip_suffix(EXPECTED), Some(printed(&plain)));
    let standalone = read(&["task", "output", "41", "--json"], c::Phase::Done, Some(END), &[&ended_job()], None);
    let shown = read(&["task", "show", "41", "--output", "--json"], c::Phase::Done, Some(END), &[&ended_job()], None);
    let (_, nested) =
        printed(&shown).trim_end().rsplit_once(",\"output\":{\"task\":41").expect("nested task output page");
    let standalone = printed(&standalone).trim_end().strip_prefix("{\"task\":41").expect("standalone page");
    assert_eq!(nested.strip_suffix('}'), Some(standalone));
    let (mut root, call) = f::read_call(&["task", "show", "41"]);
    root.serve(call, task(c::Phase::Done));
    assert_eq!(root.answer(call).expect("plain task finishes without output").stdout, plain.stdout);
    assert!(root.reads.is_empty());
}

#[test]
fn a_process_selection_reads_later_processes_but_not_earlier_ones() {
    let (mut root, call) = begin(&["task", "output", "41", "--process", "1.2"], c::Phase::Done, None);
    let earlier = place(Some(END));
    let next = cursor(7);
    root.serve(call, processes(core::slice::from_ref(&earlier), false, Some(next.clone())));
    let (_, what) = root.reads.get(&call).expect("second list page");
    assert_eq!(*what, c::Read::Processes { task: TASK, after: Some(next) });
    let selected = c::OutputProcess { process: 2, ..earlier };
    let later = c::OutputProcess { attempt: 2, process: 1, ..selected.clone() };
    root.serve(call, processes(&[selected.clone(), later.clone()], false, None));
    for (place, words) in [(selected, b"second\n".as_slice()), (later, b"later\n")] {
        let (_, what) = root.reads.get(&call).expect("selected and later output reads");
        assert_eq!(
            *what,
            c::Read::Output { task: TASK, attempt: place.attempt, process: place.process, from: c::OutputFrom::Start }
        );
        let records = List::from_boxed(Box::new([
            chunk(0, &[(c::OutputPipe::Stdout, words)]),
            end(skein_lib::len_u64(words.len())),
        ]));
        root.serve(
            call,
            c::ReadResult::Value(c::ReadValue::Output(Box::new(c::OutputPage {
                process: place,
                records,
                before: None,
                after: cursor(1),
            }))),
        );
    }
    let answer = root.answer(call).expect("selected output");
    assert_eq!(
        printed(&answer),
        "process 1.2 output:\nout| second\nEnded: exit 0 after 3 s.\nprocess 2.1 output:\nout| later\nEnded: exit 0 after 3 s.\nno more\n"
    );
}

fn fixture_line(byte: u8, words: u32) -> Box<[u8]> {
    let mut text = List::with_capacity(words.saturating_add(1));
    for _ in 0..words {
        text.push(byte).expect("fixture line");
    }
    text.push(b'\n').expect("fixture line feed");
    text.into_boxed()
}

fn chunk(at: u64, runs: &[(c::OutputPipe, &[u8])]) -> c::OutputRecord {
    let mut bytes = List::uncapped();
    let mut parts = List::uncapped();
    for &(pipe, text) in runs {
        for &byte in text {
            bytes.push(byte).expect("fixture chunk bytes");
        }
        parts
            .push(c::OutputRun { pipe, length: u32::try_from(text.len()).expect("fixture run length") })
            .expect("fixture runs");
    }
    c::OutputRecord { at, part: c::OutputPart::Chunk(c::OutputChunk { bytes: bytes.into_boxed(), runs: parts }) }
}

fn end(at: u64) -> c::OutputRecord {
    c::OutputRecord { at, part: c::OutputPart::End(END) }
}

fn ended_job() -> [c::OutputRecord; 2] {
    [chunk(0, &[(c::OutputPipe::Stdout, b"built\n"), (c::OutputPipe::Stderr, b"warning: slow\n")]), end(20)]
}

fn place(finished: Option<c::OutputEnd>) -> c::OutputProcess {
    c::OutputProcess {
        attempt: 1,
        process: 1,
        label: c::Text::new(LABEL.into(), 256).expect("bounded label"),
        started: STARTED,
        length: 20,
        gaps: 0,
        end: finished,
    }
}

fn processes(places: &[c::OutputProcess], gone: bool, after: Option<c::Cursor>) -> c::ReadResult {
    c::ReadResult::Value(c::ReadValue::Processes(Box::new(c::ProcessPage {
        processes: List::from_boxed(places.into()),
        after,
        gone,
    })))
}

fn task(phase: c::Phase) -> c::ReadResult {
    let mut task = f::waiting_goal();
    task.chip.phase = phase;
    f::task_result(task)
}

fn begin(argv: &[&str], phase: c::Phase, size: Option<u32>) -> (Harness, u32) {
    begin_with_style(argv, phase, size, CallStyle::Shell)
}

fn begin_with_style(argv: &[&str], phase: c::Phase, size: Option<u32>, style: CallStyle) -> (Harness, u32) {
    let mut root = f::choice_root_with_style(f::me(f::PARTY), style);
    if let Some(size) = size {
        root.limits.tools.text = size;
    }
    let call = root.submit(argv);
    let (_, what) = root.reads.get(&call).expect("task read");
    assert_eq!(*what, c::Read::Task { task: TASK });
    root.serve(call, task(phase));
    if root.copy_requested(call).is_some() {
        root.serve_no_copy(call);
    }
    let (_, what) = root.reads.get(&call).expect("processes read after task");
    assert_eq!(*what, c::Read::Processes { task: TASK, after: None });
    (root, call)
}

fn read(
    argv: &[&str],
    phase: c::Phase,
    finished: Option<c::OutputEnd>,
    pages: &[&[c::OutputRecord]],
    size: Option<u32>,
) -> Printed {
    read_with_style(argv, phase, finished, pages, size, CallStyle::Shell)
}

fn read_with_style(
    argv: &[&str],
    phase: c::Phase,
    finished: Option<c::OutputEnd>,
    pages: &[&[c::OutputRecord]],
    size: Option<u32>,
    style: CallStyle,
) -> Printed {
    let (mut root, call) = begin_with_style(argv, phase, size, style);
    let place = place(finished);
    root.serve(call, processes(core::slice::from_ref(&place), false, None));
    for _ in 0..=pages.len() {
        let Some((_, request)) = root.reads.get(&call) else { break };
        let c::Read::Output { task: TASK, attempt: 1, process: 1, from } = request else {
            panic!("output request: {request:?}")
        };
        let index = match from {
            c::OutputFrom::Start => 0,
            c::OutputFrom::After(cursor) => usize::from(*cursor.value.bytes().first().expect("fixture cursor byte")),
            c::OutputFrom::Before(_) | c::OutputFrom::End => panic!("output reads forward"),
        };
        let records = match pages.get(index) {
            Some(records) => List::from_boxed((*records).into()),
            None => List::uncapped(),
        };
        let before = if index == 0 { None } else { Some(cursor(index)) };
        let after = cursor(index.saturating_add(usize::from(!records.is_empty())));
        root.serve(
            call,
            c::ReadResult::Value(c::ReadValue::Output(Box::new(c::OutputPage {
                process: place.clone(),
                before,
                after,
                records,
            }))),
        );
    }
    assert!(root.reads.is_empty(), "read one page at a time until end or empty");
    root.answer(call).expect("task output printed")
}

fn cursor(index: usize) -> c::Cursor {
    c::Cursor::new(Box::new([u8::try_from(index).expect("fixture cursor index")]), 1).expect("one byte cursor")
}

#[expect(clippy::disallowed_methods, reason = "the fixture checks that rendered text is valid UTF-8")]
fn printed(answer: &Printed) -> &str {
    assert_eq!(answer.status, 0, "stderr bytes: {:?}", answer.stderr);
    core::str::from_utf8(&answer.stdout).expect("UTF-8 output")
}

fn read_on(answer: &Printed) -> &str {
    printed(answer).lines().last().expect("last output line").strip_prefix("read on with: ").expect("continuation")
}

fn follow(call: &str, pages: &[&[c::OutputRecord]], end: c::OutputEnd) -> Printed {
    let mut words = List::uncapped();
    for word in call.split_ascii_whitespace() {
        words.push(word).expect("continuation arguments");
    }
    read(words.as_slice(), c::Phase::Done, Some(end), pages, Some(SMALL))
}

fn keep_lines(answer: &Printed, out: &mut List<Box<[u8]>>) {
    for line in printed(answer).lines() {
        if let Some(text) = line.strip_prefix("out| ").or(line.strip_prefix("err| ")) {
            out.push(text.as_bytes().into()).expect("line in one of the returned pages");
        }
    }
}

#[test]
fn output_read_on_keeps_the_same_mcp_call_in_both_forms() {
    const CALL_COUNT: usize = 1;
    const CALL: &str = r#"read {"tool":"task output","arguments":{"task":41,"process":"1.1","from":6}}"#;
    let records = [chunk(0, &[(c::OutputPipe::Stdout, b"built\nhalf")])];
    for json in [false, true] {
        let argv = f::extended(READ, if json { &["--json"] } else { &[] });
        let answer = read_with_style(argv.as_slice(), c::Phase::Running, None, &[&records], None, CallStyle::Mcp);
        if json {
            let record: serde_json::Value = serde_json::from_slice(&answer.stdout).expect("output record");
            assert_eq!(record["read_on"], CALL);
        } else {
            assert_eq!(read_on(&answer), CALL);
        }
        super::mcp_calls::assert_printed_calls(&answer.stdout, CALL_COUNT);
    }
}
