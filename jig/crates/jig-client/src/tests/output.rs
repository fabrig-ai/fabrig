use crate::contract as c;
use crate::contract::OutputPipe::{Stderr, Stdout};
use crate::output::{Line, LocatedLine, Run, lines, located_lines};
use skein_lib::{List, Wall};

const LOST_BYTES: u64 = 1_048_576; // One MiB in the gap fixture.
const GAP: c::OutputPart = c::OutputPart::Gap(c::OutputGap { bytes: LOST_BYTES });

#[test]
fn a_stdout_feed_splits_text_into_lines() {
    assert_eq!(
        drawn([chunk(&[(Stdout, b"ab\ncd")])]).as_ref(),
        &[text(&[(Stdout, "ab")], Some(Stdout)), text(&[(Stdout, "cd")], None)]
    );
}

#[test]
fn a_character_survives_a_chunk_boundary() {
    assert_eq!(
        drawn([chunk(&[(Stdout, b"\xc3")]), chunk(&[(Stdout, b"\xa9")])]).as_ref(),
        &[text(&[(Stdout, "é")], None)]
    );
}

#[test]
fn a_character_appears_where_its_last_byte_falls() {
    assert_eq!(
        drawn([chunk(&[(Stdout, b"\xc3"), (Stderr, b"x"), (Stdout, b"\xa9")])]).as_ref(),
        &[text(&[(Stderr, "x"), (Stdout, "é")], None)]
    );
}

#[test]
fn invalid_and_cut_sequences_become_replacement_characters() {
    let rows: &[(&str, &[u8])] =
        &[("invalid byte", b"\xff"), ("cut at end", b"\xf0\x9f\x92"), ("cut at start", b"\xa9")];
    for (case, input) in rows {
        assert_eq!(drawn([chunk(&[(Stdout, input)])]).as_ref(), &[text(&[(Stdout, "�")], None)], "{case}");
    }
}

#[test]
fn an_invalid_prefix_does_not_eat_the_next_character() {
    assert_eq!(drawn([chunk(&[(Stdout, b"\xe2\x82\xc3\xa9")])]).as_ref(), &[text(&[(Stdout, "�é")], None)]);
}

#[test]
fn controls_are_written_as_unpadded_lowercase_hex() {
    let rows: &[(&[u8], &str)] =
        &[(b"a\x1b[31mb\r\n", r"a\u{1b}[31mb\u{d}"), (b"\0\x7f\xc2\x85\xc2\x9f\n", r"\u{0}\u{7f}\u{85}\u{9f}")];
    for (input, expected) in rows {
        assert_eq!(
            drawn([chunk(&[(Stdout, input)])]).as_ref(),
            &[text(&[(Stdout, expected)], Some(Stdout))],
            "input {input:?}"
        );
    }
}

#[test]
fn tabs_are_kept_as_they_are() {
    assert_eq!(drawn([chunk(&[(Stdout, b"a\tb")])]).as_ref(), &[text(&[(Stdout, "a\tb")], None)]);
}

#[test]
fn a_gap_stands_between_two_unterminated_lines() {
    assert_eq!(
        drawn([chunk(&[(Stdout, b"ab")]), GAP, chunk(&[(Stdout, b"cd")])]).as_ref(),
        &[text(&[(Stdout, "ab")], None), Line::Gap { bytes: LOST_BYTES }, text(&[(Stdout, "cd")], None)]
    );
}

#[test]
fn a_gap_breaks_pending_characters_in_both_pipes() {
    assert_eq!(
        drawn([chunk(&[(Stderr, b"\xc3"), (Stdout, b"\xc3")]), GAP, chunk(&[(Stdout, b"\xa9"), (Stderr, b"\xa9")])])
            .as_ref(),
        &[
            text(&[(Stderr, "�"), (Stdout, "�")], None),
            Line::Gap { bytes: LOST_BYTES },
            text(&[(Stdout, "�"), (Stderr, "�")], None),
        ]
    );
}

#[test]
fn a_stderr_feed_ends_the_shared_line() {
    assert_eq!(
        drawn([chunk(&[(Stdout, b"ab"), (Stderr, b"x\n"), (Stdout, b"cd")])]).as_ref(),
        &[text(&[(Stdout, "ab"), (Stderr, "x")], Some(Stderr)), text(&[(Stdout, "cd")], None)]
    );
}

#[test]
fn empty_lines_need_feeds_even_at_the_tail() {
    assert_eq!(
        drawn([chunk(&[(Stdout, b"\n"), (Stderr, b"\n")])]).as_ref(),
        &[text(&[], Some(Stdout)), text(&[], Some(Stderr))]
    );
}

#[test]
fn the_end_follows_even_an_unfinished_character() {
    const END: c::OutputEnd = c::OutputEnd {
        ending: c::OutputEnding::Exited { code: 0 },
        ended: Wall::EPOCH,
        read: 1, // The single lead byte, below.
        dropped: 0,
    };
    assert_eq!(
        drawn([chunk(&[(Stdout, b"\xc3")]), c::OutputPart::End(END)]).as_ref(),
        &[text(&[(Stdout, "�")], None), Line::End(END)]
    );
}

#[test]
fn a_begin_record_draws_no_line() {
    const LABEL: &[u8] = b"hook";
    let label = c::Text::new(LABEL.into(), u32::try_from(LABEL.len()).expect("label fits")).expect("UTF-8 label");
    let begin = c::OutputPart::Begin(c::OutputBegin { label, started: Wall::EPOCH });
    assert_eq!(drawn([begin]).as_ref(), &[]);
}

#[expect(clippy::disallowed_methods, reason = "the test collects its expected runs")]
fn text(runs: &[(c::OutputPipe, &str)], line_feed: Option<c::OutputPipe>) -> Line {
    let runs = runs.iter().map(|(pipe, text)| Run { pipe: *pipe, text: text.as_bytes().into() }).collect();
    Line::Text { runs, line_feed }
}

#[expect(clippy::disallowed_methods, reason = "the fixture collects bytes and their pipe runs from the same input")]
fn chunk(runs: &[(c::OutputPipe, &[u8])]) -> c::OutputPart {
    let bytes = runs.iter().flat_map(|(_, text)| text.iter().copied()).collect();
    let runs = runs
        .iter()
        .map(|(pipe, text)| c::OutputRun { pipe: *pipe, length: u32::try_from(text.len()).expect("run length fits") })
        .collect();
    c::OutputPart::Chunk(c::OutputChunk { bytes, runs: List::from_boxed(runs) })
}

fn drawn<const N: usize>(parts: [c::OutputPart; N]) -> Box<[Line]> {
    let mut at = 0u64;
    let records = parts.map(|part| {
        let record = c::OutputRecord { at, part };
        let width = match &record.part {
            c::OutputPart::Chunk(chunk) => u64::try_from(chunk.bytes.len()).expect("chunk length fits"),
            c::OutputPart::Gap(gap) => gap.bytes,
            c::OutputPart::Begin(_) | c::OutputPart::End(_) => 0,
        };
        at = at.checked_add(width).expect("record offset fits");
        record
    });
    lines(&records)
}

#[test]
fn a_line_crossing_pages_keeps_the_offset_where_it_began() {
    let first_page = c::OutputRecord { at: 0, part: chunk(&[(Stdout, b"one\nbu")]) };
    let second_page = c::OutputRecord { at: 6, part: chunk(&[(Stdout, b"ilt\n")]) };
    assert_eq!(
        located_lines(&[first_page, second_page]).as_ref(),
        &[
            LocatedLine { at: 0, line: text(&[(Stdout, "one")], Some(Stdout)) },
            LocatedLine { at: 4, line: text(&[(Stdout, "built")], Some(Stdout)) },
        ]
    );
}

#[test]
fn a_line_already_in_progress_starts_at_the_first_records_offset() {
    let record = c::OutputRecord { at: 6, part: chunk(&[(Stdout, b"ilt\n")]) };
    assert_eq!(
        located_lines(&[record]).as_ref(),
        &[LocatedLine { at: 6, line: text(&[(Stdout, "ilt")], Some(Stdout)) }]
    );
}
