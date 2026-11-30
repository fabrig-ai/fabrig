//! Apply the rendered hunks and compare their edit count with a quadratic LCS.

use core::convert::Infallible;
use skein_lib::{Buffer, Rng, diff::unified};
use skein_world::{sweep::cases, this_test};

const MAX_LINES: usize = 20;
const ALPHABET: &[&[u8]] = &[b"a", b"", b"b\rc", b"xyz", b"\xff"];
const MARKER: &[u8] = b"\\ No newline at end of file\n";

#[test]
fn short_diffs_round_trip_with_a_minimal_edit_count() {
    const FIRST_SEED: u64 = 0xD1FF_0000;
    const CASES: u64 = 4_096;
    let test = this_test!("short_diffs_round_trip_with_a_minimal_edit_count");
    cases::<_, Infallible, _>(test, FIRST_SEED..FIRST_SEED + CASES, |seed| {
        let mut rng = Rng::new(seed);
        let before = text(&mut rng);
        let after = text(&mut rng);
        let mut patch = Buffer::with_capacity(1_024);
        assert_eq!(unified(b"f", Some(&before), Some(&after), &mut patch), 0, "the whole patch must fit");
        let (applied, edits) = apply(&before, patch.as_slice());
        assert_eq!(applied, after, "applied hunks must reproduce the new bytes");
        assert_eq!(edits, minimum_edits(&before, &after), "only the shortest edit count is needed");
        Ok(())
    })
    .unwrap_or_else(|case| panic!("{case}"));
}

fn text(rng: &mut Rng) -> Vec<u8> {
    let count = rng.below(u64::try_from(MAX_LINES + 1).expect("short input"));
    let mut result = Vec::new();
    for i in 1..=count {
        let pick = rng.below(u64::try_from(ALPHABET.len()).expect("small alphabet"));
        result.extend_from_slice(ALPHABET[usize::try_from(pick).expect("alphabet index")]);
        if i != count || rng.chance(500) {
            result.push(b'\n');
        }
    }
    result
}

fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    text.split_inclusive(|&byte| byte == b'\n')
}

fn minimum_edits(before: &[u8], after: &[u8]) -> usize {
    let old: Vec<_> = lines(before).collect();
    let new: Vec<_> = lines(after).collect();
    let mut common = [[0; MAX_LINES + 1]; MAX_LINES + 1];
    for (i, a) in old.iter().enumerate() {
        for (j, b) in new.iter().enumerate() {
            common[i + 1][j + 1] = if a == b { common[i][j] + 1 } else { common[i][j + 1].max(common[i + 1][j]) };
        }
    }
    old.len() + new.len() - 2 * common[old.len()][new.len()]
}

fn apply(before: &[u8], patch: &[u8]) -> (Vec<u8>, usize) {
    if patch.is_empty() {
        return (before.to_vec(), 0);
    }
    let mut patch = lines(patch).peekable();
    assert_eq!(patch.next(), Some(b"--- a/f\n".as_slice()));
    assert_eq!(patch.next(), Some(b"+++ b/f\n".as_slice()));
    let mut old = lines(before).enumerate();
    let mut old_seen = 0;
    let mut new_seen = 0;
    let mut edits = 0;
    let mut result = Vec::new();
    while let Some(header) = patch.next() {
        let ranges = header.strip_prefix(b"@@ -").and_then(|h| h.strip_suffix(b" @@\n")).expect("hunk header");
        let (old_range, new_range) =
            core::str::from_utf8(ranges).expect("ASCII ranges").split_once(" +").expect("two ranges");
        let (old_start, old_count) = range(old_range);
        let (new_start, new_count) = range(new_range);
        assert!(old_start >= old_seen, "hunks are ordered and disjoint");
        for i in old_seen..old_start {
            let (at, line) = old.next().expect("unchanged lines between hunks");
            assert_eq!(at, i);
            result.extend_from_slice(line);
            new_seen += 1;
        }
        old_seen = old_start;
        assert_eq!(new_seen, new_start, "hunk gives the position in the new text");
        while let Some(&line) = patch.peek() {
            let Some((&prefix @ (b' ' | b'-' | b'+'), mut content)) = line.split_first() else { break };
            patch.next().expect("peeked line");
            if patch.next_if_eq(&MARKER).is_some() {
                content = content.strip_suffix(b"\n").expect("an LF was added before the marker");
            }
            if prefix != b'+' {
                let (at, original) = old.next().expect("hunk consumes a line of the old text");
                assert_eq!(at, old_seen);
                assert_eq!(original, content, "context or removal must match the original");
                old_seen += 1;
            }
            if prefix != b'-' {
                result.extend_from_slice(content);
                new_seen += 1;
            }
            if prefix != b' ' {
                edits += 1;
            }
        }
        assert_eq!(old_seen, old_start + old_count, "hunk consumes its stated count");
        assert_eq!(new_seen, new_start + new_count, "hunk produces its stated count");
    }
    for (_, line) in old {
        result.extend_from_slice(line);
    }
    (result, edits)
}

fn range(range: &str) -> (usize, usize) {
    let (start, count) = range.split_once(',').expect("start and count");
    let start: usize = start.parse().expect("decimal start");
    let count: usize = count.parse().expect("decimal count");
    if count == 0 {
        assert_eq!(start, 0, "empty range starts at zero");
        (0, count)
    } else {
        (start.checked_sub(1).expect("nonempty range is one-based"), count)
    }
}
