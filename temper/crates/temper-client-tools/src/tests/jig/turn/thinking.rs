use crate::tests::{documents, fixtures};
use jig_client::contract as c;
use serde_json::Value;
use skein_lib::{List, Rng};

const ORDINARY: &str = "Ordinary turn words";
const SUMMARY: &str = "é\"\0 and more";
const ROWS: u32 = 2; // One turn with only a summary, one with ordinary words too.
const BOUND: u32 = 256; // The generated strings below fit within sixteen four-byte characters.
const NATIVE_RESULT: u64 = crate::limits::RESULT_BYTES;

fn row(number: u32, summary: Option<&str>, words: Option<&str>) -> c::DecodedActivityLine {
    let mut blocks = List::with_capacity(2);
    if let Some(summary) = summary {
        blocks
            .push(c::Block::Thinking(c::Text::new(summary.as_bytes().into(), BOUND).expect("summary fits")))
            .expect("one summary");
    }
    if let Some(words) = words {
        blocks
            .push(c::Block::Text(c::Text::new(words.as_bytes().into(), BOUND).expect("ordinary text fits")))
            .expect("one ordinary block");
    }
    let c::ReadResult::Value(c::ReadValue::Turn(mut archive)) = fixtures::turn_blocks(blocks) else {
        panic!("a turn is supplied")
    };
    if let c::TurnRead::Decoded(turn) = &mut archive.turn {
        turn.cut = words.is_some();
    }
    let name = c::TurnName { number, ..archive.name };
    documents::turn(u64::from(number), archive.at, name, archive.turn)
}

fn page(summary: Option<[&str; 2]>, words: &str) -> c::ReadResult {
    let (first, second) = match summary {
        Some([first, second]) => (Some(first), Some(second)),
        None => (None, None),
    };
    let rows = List::from_boxed(Box::new([row(1, first, None), row(2, second, Some(words))]));
    let before = Some(fixtures::cursor());
    let after = Some(c::Cursor::new(Box::new([0xab, 0xcd]), 2).expect("after cursor"));
    c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage { cut: true, rows, before, after })))
}

fn print(page: c::ReadResult, text: u32, result: u64, rows: u32) -> Box<[u8]> {
    let mut root = fixtures::signed_in(fixtures::PARTY);
    root.root.show_activity_thinking();
    root.limits.tools.text = text;
    root.limits.tools.result_bytes = result;
    root.limits.tools.rows = rows;
    let argv = fixtures::extended(fixtures::ACTIVITY_CALL, &["--json"]);
    let call = root.submit(argv.as_slice());
    root.serve(call, page);
    let printed = root.answer(call).expect("terminal activity answer");
    assert_eq!(printed.status, 0, "{}", str::from_utf8(&printed.stderr).expect("UTF-8 diagnostic"));
    assert!(skein_lib::len_u64(printed.stdout.len()) <= result);
    printed.stdout
}

fn json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("activity JSON")
}

fn blocks(row: &mut Value) -> &mut Value {
    &mut row["event"]["owner"]["decoded"]["turn"]["decoded"]["messages"][0]["blocks"]
}

#[test]
fn a_programmatic_activity_call_does_not_select_thinking_in_json() {
    let argv = fixtures::extended(fixtures::ACTIVITY_CALL, &["--json"]);
    let (root, call) = fixtures::read_call(argv.as_slice());
    assert_eq!(
        root.reads.get(&call).expect("programmatic activity read").1,
        c::Read::Activity { task: fixtures::TASK, before: None, thinking: false }
    );
}

#[test]
fn ordinary_activity_keeps_its_page_under_either_limit() {
    // Leave the last ordinary character cut, then separately leave no encoded room.
    let text = u32::try_from(ORDINARY.len()).expect("short text");
    let summaries = Some([SUMMARY; 2]);
    let ordinary_cut = print(page(None, ORDINARY), text - 1, NATIVE_RESULT, ROWS);
    let ordinary_whole = print(page(None, ORDINARY), BOUND, NATIVE_RESULT, ROWS);
    let exact = skein_lib::len_u64(ordinary_whole.len());
    for (want, text, result) in [(ordinary_cut, text - 1, NATIVE_RESULT), (ordinary_whole, BOUND, exact)] {
        let with_thinking = print(page(summaries, ORDINARY), text, result, ROWS);
        assert_eq!(with_thinking, want, "rows, cursors, ordinary blocks and cuts stay byte-identical");
    }
}

#[test]
fn activity_thinking_spends_only_the_spare_utf8_and_encoded_bytes() {
    // Space for "é\"" (three text bytes, four encoded), but not the following NUL.
    // The first row has no ordinary blocks, so a thinking block needs no comma.
    let text = u32::try_from(ORDINARY.len()).expect("short text") + 3;
    let ordinary = print(page(None, ORDINARY), BOUND, NATIVE_RESULT, ROWS);
    let exact = skein_lib::len_u64(ordinary.len()) + 19; // {"thinking":""} + 4 encoded bytes.
    for (text, result) in [(text, NATIVE_RESULT), (BOUND, exact)] {
        let with_thinking = print(page(Some([SUMMARY; 2]), ORDINARY), text, result, ROWS);
        let mut value = json(&with_thinking);
        assert_eq!(*blocks(&mut value["rows"][0]), json(r#"[{"thinking":"é\""}]"#.as_bytes()));
        assert_eq!(blocks(&mut value["rows"][1])[0]["text"]["text"], ORDINARY);
        assert_eq!(with_thinking.len(), usize::try_from(exact).expect("short page"));
    }
}

fn varied(rng: &mut Rng) -> Box<str> {
    const GLYPHS: &[&str] = &["a", "\"", "\\", "\n", "\0", "é", "心", "🙂"];
    let mut value = List::with_capacity(BOUND);
    for _ in 0..rng.below(17) {
        let glyph = GLYPHS[usize::try_from(rng.below(skein_lib::len_u64(GLYPHS.len()))).expect("index")];
        for byte in glyph.bytes() {
            value.push(byte).expect("seeded text fits");
        }
    }
    str::from_utf8(value.as_slice()).expect("whole glyphs").into()
}

#[test]
fn deleting_seeded_optional_thinking_restores_the_ordinary_activity() {
    const CASES: u64 = 64;
    for seed in 0..CASES {
        let mut rng = Rng::new(fixtures::SEED + seed);
        let words = varied(&mut rng);
        let summaries = [varied(&mut rng), varied(&mut rng)];
        let rows = u32::try_from(rng.between(1, u64::from(ROWS))).expect("row count");
        let text = u32::try_from(rng.below(64)).expect("small text room");
        let ordinary = print(page(None, &words), text, NATIVE_RESULT, rows);
        let result = skein_lib::len_u64(ordinary.len()) + rng.below(128);
        let thinking = print(page(Some([&summaries[0], &summaries[1]]), &words), text, result, rows);
        let mut printed = json(&thinking);
        let mut used_text = 0;
        let displayed = printed["rows"].as_array_mut().expect("retained activity rows");
        for (row, summary) in
            displayed.iter_mut().zip(summaries.iter().skip(usize::try_from(ROWS - rows).expect("rows")))
        {
            let blocks = blocks(row).as_array_mut().expect("turn's ordered blocks");
            blocks.retain(|block| {
                if let Some(Value::String(prefix)) = block.get("thinking") {
                    assert!(
                        !prefix.is_empty() && summary.starts_with(prefix),
                        "seed {seed}: {prefix:?} of {summary:?}"
                    );
                    used_text += prefix.len();
                    false
                } else {
                    used_text += block["text"]["text"].as_str().expect("ordinary text").len();
                    true
                }
            });
        }
        assert!(used_text <= usize::try_from(text).expect("small text bound"), "seed {seed}: text bound");
        assert_eq!(printed, json(&ordinary), "seed {seed}");
    }
}
