//! A chat's `goals.md` (temper/docs/design/domain/copies/goals-file.md, 3).
#![cfg(test)]
#![expect(clippy::disallowed_macros, reason = "the fixtures compose goals files and label their cases")]
use temper_protocol_ways::goals::{Goal, Goals, GoalsFault, read};

const EXAMPLE: &[u8] = b"# Goals\n\n\
    ## shape: The store's new shape\nBudget: 20\n\nRewrite the store to the shape the draft names.\n\n\
    ## reads: Reads of the new shape\nAfter: shape\nBudget: 20\n\nThe reads the pages draw.\n";
const FILE_BYTES: usize = 16_384;
const TITLE_BYTES: usize = 120;
const WORDS_BYTES: usize = 4_096;
const MAX_GOALS: usize = 16;
const NAME_BYTES: usize = 32;

#[test]
fn reads_the_examples_goals_in_order_with_heading_lines() {
    assert_eq!(
        read(EXAMPLE),
        Ok(Goals {
            goals: Box::new([
                Goal {
                    name: b"shape".as_slice().into(),
                    title: b"The store's new shape".as_slice().into(),
                    after: Box::new([]),
                    budget: Some(2_000),
                    budget_line: Some(4),
                    words: b"Rewrite the store to the shape the draft names.".as_slice().into(),
                    line: 3,
                },
                Goal {
                    name: b"reads".as_slice().into(),
                    title: b"Reads of the new shape".as_slice().into(),
                    after: Box::new([b"shape".as_slice().into()]),
                    budget: Some(2_000),
                    budget_line: Some(10),
                    words: b"The reads the pages draw.".as_slice().into(),
                    line: 8,
                },
            ]),
        }),
    );
}

#[test]
fn reads_a_wait_and_words_apart_by_blank_lines() {
    let file = b"## shape: Shape\n## reads: Reads\n\nAfter: shape\n\nThe reads.\n";
    let got = read(file).expect("blank lines leave room for waits");
    let reads = got.goals.last().expect("the reads goal");
    assert_eq!(reads.after.as_ref(), [b"shape".as_slice().into()]);
    assert_eq!(reads.words.as_ref(), b"The reads.");
    assert_eq!(reads.budget, None);
}

#[test]
fn reads_waits_and_budget_separated_by_blank_lines_in_either_order() {
    let cases: &[(&[u8], u32)] = &[
        (b"## shape: Shape\r\n## reads: Reads\r\n\t\r\nBudget: 20\r\n \r\nAfter: shape\r\n", 4),
        (b"## shape: Shape\n## reads: Reads\n\nAfter: shape\n\n\nBudget: 20\n", 7),
    ];
    for &(file, budget_line) in cases {
        let got = read(file).expect("blank lines leave room for both metadata lines");
        let reads = got.goals.last().expect("the reads goal");
        assert_eq!(reads.after.as_ref(), [b"shape".as_slice().into()]);
        assert_eq!((reads.budget, reads.budget_line), (Some(2_000), Some(budget_line)));
    }
}

#[test]
fn reads_every_wait_in_a_milestone_with_spaced_headings() {
    let file = b"## shape: Shape\n\nThe shape.\n\n\
        ## reads: Reads\n\nAfter: shape\n\nThe reads.\n\n\
        ## writes: Writes\n\nAfter: shape\n\nThe writes.\n\n\
        ## pages: Pages\n\nAfter: reads, writes\n\nThe pages.\n";
    let got = read(file).expect("the milestone's goals");
    let expected: &[(&[u8], &[&[u8]])] =
        &[(b"shape", &[]), (b"reads", &[b"shape"]), (b"writes", &[b"shape"]), (b"pages", &[b"reads", b"writes"])];
    assert_eq!(got.goals.len(), expected.len());
    for (goal, &(name, waits)) in got.goals.iter().zip(expected) {
        assert_eq!(goal.name.as_ref(), name);
        assert_eq!(goal.after.len(), waits.len(), "{name:?}");
        for (wait, &expected) in goal.after.iter().zip(waits) {
            assert_eq!(wait.as_ref(), expected, "{name:?}");
        }
    }
}

#[test]
fn refuses_metadata_after_the_goal_words_begin() {
    const AFTER: &[u8] = b"`After:` goes straight under its goal's heading, before its words";
    const BUDGET: &[u8] = b"`Budget:` goes straight under its goal's heading, before its words";
    let cases: &[(&[u8], u32, &[u8])] = &[
        (b"## shape: Shape\nWords\nAfter: shape", 3, AFTER),
        (b"## shape: Shape\nWords\nBudget: 20", 3, BUDGET),
        (b"## shape: The store's new shape\nRewrite the store to the shape the draft names.\nBudget: 20", 3, BUDGET),
        (b"## shape: Shape\nWords\n\nAfter:shape\nBudget: 20\n## No colon", 4, AFTER),
    ];
    for &(file, line, why) in cases {
        assert_fault(file, line, why);
    }
}

#[test]
fn reports_only_the_first_fault_at_its_line() {
    const HEADING: &[u8] = b"a goal begins with a line `## NAME: TITLE`";
    const BUDGET: &[u8] = b"`Budget:` takes an amount with at most two decimals, as 130 or 1.25";
    const TITLE: &[u8] = b"a goal's title is 1 to 120 bytes with no control character";
    let example = fixture_utf8(EXAMPLE).expect("the design's example is UTF-8");
    let unknown = example.replace("After: shape", "After: pages");
    let cases: &[(&[u8], u32, &[u8])] = &[
        (b"# Goals\n\nPreamble.", 1, b"holds no goal; a goal begins with a line `## NAME: TITLE`"),
        (b"# Goals\n## No colon\n## shape: Shape", 2, HEADING),
        (b"##\n## shape: Shape", 1, HEADING),
        (b"## shape: Shape\n## shape: Again", 2, b"goal name `shape` is written twice"),
        (unknown.as_bytes(), 9, b"`After:` names `pages`, which no goal before this one is"),
        (
            b"## shape: Shape\nAfter: reads\n## reads: Reads",
            2,
            b"`After:` names `reads`, which no goal before this one is",
        ),
        (b"## shape: Shape\nAfter: shape", 2, b"`After:` names `shape`, which no goal before this one is"),
        (b"## shape: Shape\n## reads: Reads\nAfter: shape, shape", 3, b"`After:` names `shape` twice"),
        (b"## shape: Shape\n## reads: Reads\nAfter: shape\n\nAfter: shape", 5, b"`After:` is written twice"),
        (b"## shape: Shape\nAfter:", 2, b"`After:` takes 1 to 16 names of earlier goals"),
        (b"## shape: Shape\nBudget: 0\n\nBudget: 20", 4, b"`Budget:` is written twice"),
        (b"## shape: Shape\nBudget: 1.005\n## No colon", 2, BUDGET),
        (b"## shape: Shape\nBudget: 184467440737095516.16", 2, BUDGET),
        (b"## shape: Shape\nBudget: +20", 2, BUDGET),
        (b"## shape: Shape\nBudget: 20 ", 2, BUDGET),
        (b"## shape: ", 1, TITLE),
        (b"## shape: A\tB", 1, TITLE),
        (b"## shape: A\xc2\x85B", 1, TITLE),
        (b"## shape: Shape\nText\xff", 1, b"a goals file is UTF-8"),
    ];
    for &(bytes, line, why) in cases {
        assert_fault(bytes, line, why);
    }
}

#[test]
#[expect(clippy::disallowed_types, reason = "the test writes a file at the bound into a string")]
fn accepts_maximum_file_goal_title_and_words_sizes() {
    use core::fmt::Write as _;
    let title = "é".repeat(TITLE_BYTES.checked_div("é".len()).expect("the character takes two bytes"));
    let words = "w".repeat(WORDS_BYTES);
    let name = "a".repeat(NAME_BYTES);
    let mut body = headings(MAX_GOALS.saturating_sub(1));
    let mut after = String::from("g0");
    for n in 1..MAX_GOALS.saturating_sub(1) {
        write!(after, ", g{n}").expect("writing to a string");
    }
    writeln!(body, "## {name}: {title}\nBudget: 184467440737095516.15\nAfter: {after}\n\n{words}")
        .expect("writing to a string");
    let preamble_bytes = FILE_BYTES.checked_sub(body.len()).expect("the goals leave room for a preamble");
    let file = format!("{}\n{body}", "p".repeat(preamble_bytes.saturating_sub(1)));
    let got = read(file.as_bytes()).expect("the file fits at each bound");
    let last = got.goals.last().expect("a file of goals");
    assert_eq!(got.goals.len(), MAX_GOALS);
    assert_eq!(last.name.as_ref(), name.as_bytes());
    assert_eq!(last.title.as_ref(), title.as_bytes());
    assert_eq!(last.budget, Some(u64::MAX));
    assert_eq!(last.after.len(), MAX_GOALS.saturating_sub(1));
    assert_eq!(last.words.as_ref(), words.as_bytes());
}

#[test]
fn refuses_one_past_each_size_bound() {
    let long_file =
        format!("{}\n## g: Goal", "p".repeat(FILE_BYTES.saturating_sub("\n## g: Goal".len()).saturating_add(1)));
    let too_many = headings(MAX_GOALS.saturating_add(1));
    let long_title = format!("## shape: {}z", "é".repeat(TITLE_BYTES.checked_div("é".len()).expect("two bytes")));
    let long_words = format!("## shape: Shape\n{}\nz\n## Not a goal", "w".repeat(WORDS_BYTES.saturating_sub(1)));
    let long_name = format!("## {}: Shape", "a".repeat(NAME_BYTES.saturating_add(1)));
    for (text, line, why) in [
        (long_file, 1, "a goals file holds at most 16,384 bytes"),
        (too_many, 17, "a goals file holds at most 16 goals"),
        (long_title, 1, "a goal's title is 1 to 120 bytes with no control character"),
        (long_words, 3, "a goal's words hold at most 4,096 bytes"),
        (
            long_name,
            1,
            "`aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter",
        ),
    ] {
        assert_fault(text.as_bytes(), line, why.as_bytes());
    }
}

#[expect(clippy::disallowed_types, reason = "fixtures compose arbitrarily many goal headings")]
fn headings(count: usize) -> String {
    use core::fmt::Write as _;
    let mut body = String::new();
    for n in 0..count {
        writeln!(body, "## g{n}: Goal {n}").expect("writing to a string");
    }
    body
}

#[expect(
    clippy::disallowed_methods,
    reason = "test fixtures convert their known text and show invalid bytes on failure"
)]
fn fixture_utf8(bytes: &[u8]) -> Result<&str, core::str::Utf8Error> {
    core::str::from_utf8(bytes)
}

fn assert_fault(bytes: &[u8], line: u32, why: &[u8]) {
    assert_eq!(read(bytes), Err(GoalsFault { line, why: why.into() }), "{:?}", fixture_utf8(bytes));
}

#[expect(clippy::disallowed_types, reason = "fixtures compose goals files and their expected records")]
mod fuzzy {
    use super::*;
    use core::fmt::Write as _;
    use skein_lib::Rng;
    use temper_protocol_ways::Name;

    const SEEDS: u64 = 256;
    const MAX_WORD_ROWS: u64 = 6;
    const MAX_ROW_LETTERS: u64 = 14;
    const MAX_SUFFIX: u64 = 27; // Leaves room for "g15-" in a 32-byte name.
    const MAX_TITLE_LETTERS: u64 = 60; // The title's 120 bytes, using two-byte letters.

    #[test]
    fn bounded_goal_files_read_to_the_records_they_describe_twice() {
        for seed in 0..SEEDS {
            let (file, expected) = file(&mut Rng::new(seed));
            let expected = Ok(expected);
            assert_eq!(read(file.as_bytes()), expected, "seed {seed}");
            assert_eq!(read(file.as_bytes()), expected, "seed {seed} replay");
        }
    }

    fn file(rng: &mut Rng) -> (String, Goals) {
        let mut file = String::from("# Goals\n\n");
        let mut goals: Vec<Goal> = Vec::new();
        let max = u64::try_from(MAX_GOALS).expect("the goal bound fits");
        for n in 0..rng.between(1, max) {
            let line = u32::try_from(file.lines().count()).expect("the line count fits").saturating_add(1);
            let name = format!("g{n}-{}", letters(rng, 1, MAX_SUFFIX, b'a'));
            let title = "é".repeat(usize::try_from(rng.between(1, MAX_TITLE_LETTERS)).expect("title length fits"));
            writeln!(file, "## {name}: {title}").expect("writing to a string");
            let after = waits(rng, &goals);
            let budget: Option<(u64, u64, u32)> = match rng.below(4) {
                0 => None,
                1 => Some((rng.below(100), 0, 0)),
                2 => Some((rng.below(100), rng.below(10).saturating_mul(10), 1)),
                _ => Some((rng.below(100), rng.below(100), 2)),
            };
            let mut wait_line = String::new();
            let mut separator = "After: ";
            for name in &after {
                wait_line.push_str(separator);
                wait_line.push_str(fixture_utf8(name).expect("written name"));
                separator = ", ";
            }
            if !wait_line.is_empty() {
                wait_line.push('\n');
            }
            let (budget_line, budget) = if let Some((whole, cents, digits)) = budget {
                let line = match digits {
                    0 => format!("Budget: {whole}\n"),
                    1 => format!("Budget: {whole}.{}\n", cents.checked_div(10).expect("tenths")),
                    _ => format!("Budget: {whole}.{cents:02}\n"),
                };
                (line, Some(whole.saturating_mul(100).saturating_add(cents)))
            } else {
                (String::new(), None)
            };
            let mut metadata_line = line.saturating_add(blanks(rng, &mut file));
            let mut source = None;
            for metadata in if rng.below(2) == 0 { [wait_line, budget_line] } else { [budget_line, wait_line] } {
                if metadata.is_empty() {
                    continue;
                }
                metadata_line = metadata_line.saturating_add(1);
                if metadata.starts_with("Budget:") {
                    source = Some(metadata_line);
                }
                file.push_str(&metadata);
                metadata_line = metadata_line.saturating_add(blanks(rng, &mut file));
            }
            let words = words(rng);
            writeln!(file, "{words}\n").expect("writing to a string");
            goals.push(Goal {
                name: name.into_bytes().into_boxed_slice(),
                title: title.into_bytes().into_boxed_slice(),
                after: after.into_boxed_slice(),
                budget,
                budget_line: source,
                words: words.into_bytes().into_boxed_slice(),
                line,
            });
        }
        (file, Goals { goals: goals.into_boxed_slice() })
    }

    fn blanks(rng: &mut Rng, file: &mut String) -> u32 {
        let count = u32::try_from(rng.below(3)).expect("at most two blank lines");
        for _ in 0..count {
            file.push('\n');
        }
        count
    }

    fn waits(rng: &mut Rng, goals: &[Goal]) -> Vec<Name> {
        let mut after = Vec::new();
        for goal in goals {
            match rng.below(3) {
                0 => (),
                1 => after.push(goal.name.clone()),
                _ => after.insert(0, goal.name.clone()),
            }
        }
        after
    }

    fn words(rng: &mut Rng) -> String {
        let mut words = String::new();
        for row in 0..rng.between(0, MAX_WORD_ROWS) {
            if row != 0 {
                words.push_str(if rng.below(2) == 0 { "\n" } else { "\n\n" });
            }
            words.push_str(&letters(rng, 1, MAX_ROW_LETTERS, b'A'));
        }
        words
    }

    fn letters(rng: &mut Rng, low: u64, high: u64, first: u8) -> String {
        let mut letters = String::new();
        for _ in 0..rng.between(low, high) {
            let index = u8::try_from(rng.below(26)).expect("an alphabet index");
            letters.push(char::from(first.saturating_add(index)));
        }
        letters
    }
}
