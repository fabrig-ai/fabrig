use crate::{
    Buffer, bytes,
    diff::{Counts, counts, unified},
    len_u64,
};

const NAME: &[u8] = b"plan.md";
const HEADERS: &[u8] = b"--- a/plan.md\n+++ b/plan.md\n";

fn check_diff(before: Option<&[u8]>, after: Option<&[u8]>, expected: &[u8]) {
    let mut out = Buffer::with_capacity(512);
    assert_eq!(unified(NAME, before, after, &mut out), 0);
    assert_eq!(out.as_slice(), expected);
}

#[expect(clippy::disallowed_methods, reason = "count the emitted lines independently of the diff's line scanner")]
fn rendered_counts(diff: &[u8]) -> Counts {
    let mut counts = Counts { added: 0, removed: 0 };
    for line in diff.split(|&byte| byte == b'\n').skip(2) {
        match line.first() {
            Some(b'+') => counts.added = counts.added.checked_add(1).expect("the test diff fits a buffer"),
            Some(b'-') => counts.removed = counts.removed.checked_add(1).expect("the test diff fits a buffer"),
            _ => (),
        }
    }
    counts
}

#[test]
fn counts_agree_with_the_complete_diff() {
    type Case<'a> = (Option<&'a [u8]>, Option<&'a [u8]>, u32, u32);
    let cases: &[Case<'_>] = &[
        (None, Some(b"x\ny\n"), 2, 0),
        (Some(b"x\ny\n"), None, 0, 2),
        (None, Some(b""), 0, 0),
        (Some(b"a\nb\nc\n"), Some(b"a\nB\nc\n"), 1, 1),
        (Some(b"a\nb\nc\n"), Some(b"a\nB\nc\nd\n"), 2, 1),
        (Some(b"a\nb\n"), Some(b"a\nb\nb\n"), 1, 0),
        (Some(b"a\nb\n"), Some(b"a\nb"), 1, 1),
        (Some(b"a\nb\n"), Some(b"a\nb\n"), 0, 0),
    ];
    let mut out = Buffer::with_capacity(512);
    for &(before, after, added, removed) in cases {
        assert_eq!(unified(NAME, before, after, &mut out), 0);
        let counted = counts(before, after);
        assert_eq!(counted, rendered_counts(out.as_slice()), "{before:?} -> {after:?}");
        assert_eq!(counted, Counts { added, removed }, "{before:?} -> {after:?}");
        out.clear();
    }
}

#[test]
fn equal_texts_leave_existing_output_untouched() {
    let mut out = Buffer::with_capacity(128);
    out.put(b"previous diff\n").expect("the prefix fits");
    assert_eq!(unified(NAME, Some(b"same\n"), Some(b"same\n"), &mut out), 0);
    assert_eq!(out.as_slice(), b"previous diff\n");
}

#[test]
fn one_change_has_three_lines_of_context_on_each_side() {
    let before = b"1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18\n19\n20\n";
    let after = b"1\n2\n3\n4\n5\n6\n7\n8\n9\nten\n11\n12\n13\n14\n15\n16\n17\n18\n19\n20\n";
    check_diff(
        Some(before),
        Some(after),
        b"--- a/plan.md\n+++ b/plan.md\n@@ -7,7 +7,7 @@\n 7\n 8\n 9\n-10\n+ten\n 11\n 12\n 13\n",
    );
}

#[test]
fn addition_and_removal_use_dev_null_and_zero_ranges() {
    let text = Some(b"a\nb\n".as_slice());
    check_diff(None, text, b"--- /dev/null\n+++ b/plan.md\n@@ -0,0 +1,2 @@\n+a\n+b\n");
    check_diff(text, None, b"--- a/plan.md\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-a\n-b\n");
}

#[test]
fn an_empty_file_is_present() {
    check_diff(None, Some(b""), b"--- /dev/null\n+++ b/plan.md\n");
    check_diff(Some(b""), None, b"--- a/plan.md\n+++ /dev/null\n");
}

#[test]
fn an_unterminated_line_gets_its_own_marker() {
    check_diff(
        Some(b"a"),
        Some(b"b"),
        b"--- a/plan.md\n+++ b/plan.md\n@@ -1,1 +1,1 @@\n-a\n\\ No newline at end of file\n+b\n\\ No newline at end of file\n",
    );
    check_diff(
        Some(b"a"),
        Some(b"a\n"),
        b"--- a/plan.md\n+++ b/plan.md\n@@ -1,1 +1,1 @@\n-a\n\\ No newline at end of file\n+a\n",
    );
    check_diff(
        Some(b"a\nsame"),
        Some(b"b\nsame"),
        b"--- a/plan.md\n+++ b/plan.md\n@@ -1,2 +1,2 @@\n-a\n+b\n same\n\\ No newline at end of file\n",
    );
}

#[test]
fn six_unchanged_lines_join_hunks_and_seven_split_them() {
    check_diff(
        Some(b"x\n1\n2\n3\n4\n5\n6\ny\n"),
        Some(b"1\n2\n3\n4\n5\n6\nz\n"),
        b"--- a/plan.md\n+++ b/plan.md\n@@ -1,8 +1,7 @@\n-x\n 1\n 2\n 3\n 4\n 5\n 6\n-y\n+z\n",
    );
    check_diff(
        Some(b"x\n1\n2\n3\n4\n5\n6\n7\ny\n"),
        Some(b"1\n2\n3\n4\n5\n6\n7\nz\n"),
        b"--- a/plan.md\n+++ b/plan.md\n@@ -1,4 +1,3 @@\n-x\n 1\n 2\n 3\n@@ -6,4 +5,4 @@\n 5\n 6\n 7\n-y\n+z\n",
    );
}

#[test]
fn a_short_buffer_cuts_at_the_first_line_that_does_not_fit() {
    const KEPT: &[u8] = b"--- /dev/null\n+++ b/plan.md\n@@ -0,0 +1,4 @@\n+a\n+b\n";
    const CUT: &[u8] = b"+a longer line\n+z\n";
    const AFTER: &[u8] = b"a\nb\na longer line\nz\n";
    const PREFIX: &[u8] = b"previous diff\n";
    let len = u32::try_from(KEPT.len()).expect("a small diff prefix");
    let total = len_u64(KEPT.len() + CUT.len());
    // Extra room for +z, but not for the line before it.
    let prefix_len = u32::try_from(PREFIX.len()).expect("a small earlier diff");
    let mut out = Buffer::with_capacity(prefix_len + len + 4);
    out.put(PREFIX).expect("the earlier diff fits");
    assert_eq!(unified(NAME, None, Some(AFTER), &mut out), len_u64(CUT.len()));
    assert_eq!(&out.as_slice()[..PREFIX.len()], PREFIX);
    assert_eq!(&out.as_slice()[PREFIX.len()..], KEPT);

    // One file header fits, but both must fit before either is written.
    let mut tiny = Buffer::with_capacity(18);
    assert_eq!(unified(NAME, None, Some(AFTER), &mut tiny), total);
    assert!(tiny.is_empty());
}

#[test]
fn maximal_disjoint_texts_render_a_whole_replacement() {
    const MAX_BYTES: usize = 65_536;
    const HUNK: &[u8] = b"@@ -1,32768 +1,32768 @@\n";
    let mut old = bytes::zeroed(MAX_BYTES);
    let mut new = bytes::zeroed(MAX_BYTES);
    old.as_chunks_mut::<2>().0.fill(*b"a\n");
    new.as_chunks_mut::<2>().0.fill(*b"b\n");
    let prefix = HEADERS.len() + HUNK.len();
    let middle = prefix + MAX_BYTES / 2 * 3;
    let end = middle + MAX_BYTES / 2 * 3;
    let mut out = Buffer::with_capacity(u32::try_from(end).expect("the whole replacement fits a buffer"));
    assert_eq!(unified(NAME, Some(&old), Some(&new), &mut out), 0);
    let rendered = out.as_slice();
    assert_eq!(&rendered[..HEADERS.len()], HEADERS);
    assert_eq!(&rendered[HEADERS.len()..prefix], HUNK);
    assert_eq!(rendered.len(), end);
    for line in rendered[prefix..middle].as_chunks::<3>().0 {
        assert_eq!(line, b"-a\n");
    }
    for line in rendered[middle..].as_chunks::<3>().0 {
        assert_eq!(line, b"+b\n");
    }
}

#[test]
fn maximal_texts_with_a_small_change_keep_a_small_hunk() {
    const MAX_BYTES: usize = 65_536;
    const MIDDLE: usize = MAX_BYTES / 2;
    let mut old = bytes::zeroed(MAX_BYTES);
    old.as_chunks_mut::<2>().0.fill(*b"a\n");
    old[MIDDLE] = b'x';
    let mut new = bytes::copy_of(&old);
    new[MIDDLE] = b'y';
    check_diff(
        Some(&old),
        Some(&new),
        b"--- a/plan.md\n+++ b/plan.md\n@@ -16382,7 +16382,7 @@\n a\n a\n a\n-x\n+y\n a\n a\n a\n",
    );
}

#[test]
fn a_long_text_with_one_change_keeps_a_small_hunk() {
    const LINES: usize = 8_192;
    const LINE: &[u8; 18] = b"an unchanged line\n";
    const MIDDLE: usize = LINES / 2 * LINE.len();
    let mut old = bytes::zeroed(LINES * LINE.len());
    old.as_chunks_mut::<{ LINE.len() }>().0.fill(*LINE);
    let mut new = bytes::copy_of(&old);
    new[MIDDLE] = b'A';
    check_diff(
        Some(&old),
        Some(&new),
        b"--- a/plan.md\n+++ b/plan.md\n@@ -4094,7 +4094,7 @@\n an unchanged line\n an unchanged line\n an unchanged line\n-an unchanged line\n+An unchanged line\n an unchanged line\n an unchanged line\n an unchanged line\n",
    );
    assert_eq!(counts(Some(&old), Some(&new)), Counts { added: 1, removed: 1 });
}

#[test]
fn an_oversized_middle_is_replaced_with_context_from_the_shared_ends() {
    const LINE_BYTES: usize = 65_536;
    const PREFIX: &[u8] = b"ignored start\nfirst\nsecond\nthird\n";
    const SUFFIX: &[u8] = b"fourth\nfifth\nsixth\nignored end\n";
    let mut long = bytes::zeroed(LINE_BYTES);
    long.fill(b'a');
    let old = bytes::concat(&[PREFIX, &long, b"\ncommon\nold\n", SUFFIX]);
    long.fill(b'b');
    let new = bytes::concat(&[PREFIX, &long, b"\ncommon\nnew\n", SUFFIX]);
    let expected = bytes::concat(&[
        HEADERS,
        b"@@ -2,9 +2,9 @@\n first\n second\n third\n-",
        &old[PREFIX.len()..][..LINE_BYTES],
        b"\n-common\n-old\n+",
        &new[PREFIX.len()..][..LINE_BYTES],
        b"\n+common\n+new\n fourth\n fifth\n sixth\n",
    ]);
    let mut out = Buffer::with_capacity(u32::try_from(expected.len()).expect("the expected patch fits a buffer"));
    assert_eq!(unified(NAME, Some(&old), Some(&new), &mut out), 0);
    assert!(
        out.as_slice() == expected.as_ref(),
        "replace even the common interior line, with just three shared lines per end"
    );
    let counted = counts(Some(&old), Some(&new));
    assert_eq!(counted, rendered_counts(out.as_slice()));
    assert_eq!(counted, Counts { added: 3, removed: 3 });
}

#[test]
fn an_exhausted_search_replaces_even_a_common_line() {
    const LINES: usize = 400;
    const PREFIX: &[u8] = b"--- a/plan.md\n+++ b/plan.md\n@@ -1,402 +1,402 @@\n first\n-a\n-c\n-a\n";
    let mut old = [b'\n'; 2 * LINES];
    let mut new = old;
    old.as_chunks_mut::<2>().0.fill(*b"a\n");
    new.as_chunks_mut::<2>().0.fill(*b"b\n");
    old[2] = b'c';
    new[2] = b'c';
    let old = bytes::concat(&[b"first\n", &old, b"last\n"]);
    let new = bytes::concat(&[b"first\n", &new, b"last\n"]);
    let mut out = Buffer::with_capacity(4_096);
    assert_eq!(unified(NAME, Some(&old), Some(&new), &mut out), 0);
    assert_eq!(out.as_slice().get(..PREFIX.len()), Some(PREFIX), "fallback removes even a common interior line");
    assert!(out.as_slice().ends_with(b"+b\n last\n"));
    let counted = counts(Some(&old), Some(&new));
    assert_eq!(counted, rendered_counts(out.as_slice()));
    assert_eq!(counted, Counts { added: 400, removed: 400 });
}
