//! Grant lines in role words (temper/docs/design/protocol/way-file.md, 7.2 and 10).
#![cfg(test)]
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "test fixtures build grant values and arbitrary prose with ordinary Rust"
)]

use temper_protocol_ways::{Fault, Grant, GrantValue, GrantValue::*, GrantedValue, read_grant, write_grant};

const EXAMPLE_WORDS: &[u8] =
    b"Keep CI green.\n\nWays: hand-it-over, milestone\nMay set: llm\nMay tighten: ci, approvals\n";
const EXAMPLE_LINES: &[u8] = b"Ways: hand-it-over, milestone\nMay set: llm\nMay tighten: ci, approvals\n";
const SIXTEEN_WAYS: &str = "a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p";
const EIGHT_VALUES: &str = "ci, up_to_date, approvals, llm, producer, questions, priority, deadline";
const NAME_BYTES: usize = 32; // protocol/temper-dir.md, 4
const LONG_NAME: &str = "abcdefghijklmnopqrstuvwxyz0123-4";

fn grant(ways: &[&str], set: &[GrantValue], tighten: &[GrantValue]) -> Grant {
    let values = set
        .iter()
        .map(|&value| GrantedValue { value, tighten: false })
        .chain(tighten.iter().map(|&value| GrantedValue { value, tighten: true }))
        .collect();
    Grant { ways: ways.iter().map(|way| way.as_bytes().into()).collect(), values }
}

fn example_grant() -> Grant {
    grant(&["hand-it-over", "milestone"], &[Llm], &[Ci, Approvals])
}

#[test]
fn malformed_grants_report_their_line_and_reason() {
    let too_many_ways = format!("Ways: {SIXTEEN_WAYS}, q\n");
    let too_many_values = format!("Ways: a\nMay set: {EIGHT_VALUES}, ci\n");
    let name_too_long = format!("{LONG_NAME}a");
    let long_way = format!("Ways: {name_too_long}\n");
    let long_way_why =
        format!("`{name_too_long}` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter");
    for (words, line, why) in [
        (
            "Do reviews.\nWays: Review\n",
            2,
            "`Review` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter",
        ),
        (&long_way, 1, &long_way_why),
        ("Ways: , a", 1, "`` is no name: 1 to 32 lowercase letters, digits and `-`, from a letter"),
        ("Prose\nWays: a, a\n", 2, "`Ways:` names `a` twice"),
        (&too_many_ways, 1, "`Ways:`: 1 to 16 ways"),
        ("Ways:", 1, "`Ways:`: 1 to 16 ways"),
        ("Ways: a\nMay set: model\n", 2, "`May set:` names unknown value `model`"),
        (
            "Ways: a\n\nKeep CI green.\n\nOnly tighter.\nMay tighten: llm\n",
            6,
            "`May tighten:` names `llm`, which only `May set:` gives",
        ),
        ("Ways: a\nMay set: ci, ci\n", 2, "`May set:` names `ci` twice"),
        ("Ways: a\nMay set: ci\nMay tighten: ci\n", 3, "`May tighten:` names `ci`, which `May set:` already names"),
        ("May tighten: ci\n\nMay set: ci\nWays: a\n", 3, "`May set:` names `ci`, which `May tighten:` already names"),
        ("Ways: a\n\nWays: b\n", 3, "`Ways:` is written twice"),
        ("Ways: a\nMay set: ci\nMay set: llm\n", 3, "`May set:` is written twice"),
        ("Ways: a\nMay tighten: ci\nMay tighten: approvals\n", 3, "`May tighten:` is written twice"),
        ("Do reviews.\nMay set: ci\n", 2, "`May set:` needs a `Ways:` line"),
        ("May tighten: ci\n", 1, "`May tighten:` needs a `Ways:` line"),
        (&too_many_values, 2, "`May set:`: 1 to 8 values"),
        ("Ways: a\nMay set: \n", 2, "`May set:`: 1 to 8 values"),
        ("Ways: a\nMay tighten: \n", 2, "`May tighten:`: 1 to 8 values"),
    ] {
        let expected: Box<[Fault]> = Box::new([Fault { path: Box::default(), line, why: why.as_bytes().into() }]);
        assert_eq!(read_grant(words.as_bytes()), Err(expected), "{words:?}");
    }
}

#[test]
fn grant_lines_in_prose_read_in_their_contract_order() {
    let largest = format!("Ways: {SIXTEEN_WAYS}\nMay set: {EIGHT_VALUES}\n");
    let longest = format!("Ways: {LONG_NAME}");
    for (words, expected) in [
        (EXAMPLE_WORDS, example_grant()),
        (b"Ways:  a ,b", grant(&["a", "b"], &[], &[])),
        (
            b"Own reviews.\nMay tighten: approvals, up_to_date\n\nWays: a\nMay set: producer, ci\nKeep the queue clear.",
            grant(&["a"], &[Producer, Ci], &[Approvals, UpToDate]),
        ),
        (
            largest.as_bytes(),
            grant(
                &["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p"],
                &[Ci, UpToDate, Approvals, Llm, Producer, Questions, Priority, Deadline],
                &[],
            ),
        ),
        (longest.as_bytes(), grant(&[LONG_NAME], &[], &[])),
    ] {
        assert_eq!(read_grant(words), Ok(Some(expected)), "{words:?}");
    }
}

#[test]
fn unmarked_lines_do_not_grant_any_ways() {
    for words in [
        "",
        "Ways of working\nKeep CI green.",
        "  Ways: a\n  May set: ci\n",
        "Keep `Ways: a` in the example.\nways: a\n",
    ] {
        assert_eq!(read_grant(words.as_bytes()), Ok(None), "{words:?}");
    }
}

#[test]
fn writer_emits_only_the_grants_canonical_lines() {
    for (grant, lines) in [
        (example_grant(), EXAMPLE_LINES),
        (grant(&["a"], &[Llm], &[]), b"Ways: a\nMay set: llm\n"),
        (grant(&["a"], &[], &[Ci]), b"Ways: a\nMay tighten: ci\n"),
        (grant(&["a"], &[], &[]), b"Ways: a\n"),
    ] {
        assert_eq!(write_grant(&grant).as_ref(), lines);
    }
}

#[test]
fn gives_distinguishes_free_tighten_only_and_absent_values() {
    let grant = example_grant();
    for (value, expected) in [(Llm, Some(false)), (Ci, Some(true)), (Priority, None)] {
        assert_eq!(grant.gives(value), expected, "{value:?}");
    }
}

mod fuzzy {
    use super::*;
    use skein_lib::Rng;

    const SEEDS: u64 = 256;
    const MAX_WAYS: usize = 16; // protocol/way-file.md, 7.2
    const PROSE_BYTES: u64 = 1_024;
    const SUFFIX_BYTES: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789-";

    #[test]
    fn grants_appended_to_arbitrary_words_round_trip_twice() {
        for seed in 0..SEEDS {
            let mut rng = Rng::new(seed);
            let grant = random_grant(&mut rng);
            let mut words = prose(&mut rng);
            words.extend_from_slice(&write_grant(&grant));
            let expected = Ok(Some(grant));
            assert_eq!(read_grant(&words), expected, "seed {seed}");
            assert_eq!(read_grant(&words), expected, "seed {seed} replay");
        }
    }

    fn random_grant(rng: &mut Rng) -> Grant {
        let count = index(rng, 1, MAX_WAYS);
        let mut ways = Vec::with_capacity(count);
        for _ in 0..count {
            let way = random_way(rng);
            if !ways.contains(&way) {
                ways.push(way);
            }
        }
        let mut values = [Ci, UpToDate, Approvals, Llm, Producer, Questions, Priority, Deadline];
        let last = values.len().saturating_sub(1);
        for at in 0..last {
            let next = index(rng, at, last);
            values.swap(at, next);
        }
        let mut set = Vec::new();
        let mut tighten = Vec::new();
        for value in values {
            let modes = match value {
                Ci | UpToDate | Approvals => 3,
                Llm | Producer | Questions | Priority | Deadline => 2,
            };
            match rng.below(modes) {
                0 => (),
                1 => set.push(GrantedValue { value, tighten: false }),
                _ => tighten.push(GrantedValue { value, tighten: true }),
            }
        }
        set.extend(tighten);
        Grant { ways: ways.into_boxed_slice(), values: set.into_boxed_slice() }
    }

    fn random_way(rng: &mut Rng) -> Box<[u8]> {
        let len = index(rng, 1, NAME_BYTES);
        let mut way = Vec::with_capacity(len);
        let initial = u8::try_from(rng.between(u64::from(b'a'), u64::from(b'z'))).expect("a lowercase ASCII byte");
        way.push(initial);
        for _ in 1..len {
            let last = SUFFIX_BYTES.len().saturating_sub(1);
            let next = index(rng, 0, last);
            way.push(*SUFFIX_BYTES.get(next).expect("an index within the name alphabet"));
        }
        way.into_boxed_slice()
    }

    fn index(rng: &mut Rng, first: usize, last: usize) -> usize {
        let first = u64::try_from(first).expect("first index fits u64");
        let last = u64::try_from(last).expect("last index fits u64");
        usize::try_from(rng.between(first, last)).expect("an index between two usizes")
    }

    fn prose(rng: &mut Rng) -> Vec<u8> {
        // Start each prose line with a non-marker byte, leaving the rest arbitrary.
        let mut words = vec![b'>'];
        for _ in 0..rng.between(0, PROSE_BYTES) {
            let byte = u8::try_from(rng.below(256)).expect("a byte from its full range");
            words.push(byte);
            if byte == b'\n' {
                words.push(b'>');
            }
        }
        words.extend_from_slice(b"\n\n");
        words
    }
}
