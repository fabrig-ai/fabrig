use crate::{DiffLine, diff_lines};

const CHANGES: &[u8] = b"\
--- a/src/io/uring.c\n\
+++ b/src/io/uring.c\n\
@@ -208,4 +210,6 @@\n\
\x20x\n\
+y\n\
-z\n\
--- a/not-a-file-header\n\
+++ b/not-a-file-header\n\
+\n\
\x20w\n\
+last\n\
@@ -400,1 +404,1 @@\n\
-before\n\
+after\n\
--- /dev/null\n\
+++ b/new file\n\
@@ -0,0 +1,1 @@\n\
+\xff\n\
\\ No newline at end of file\n\
--- a/removed\n\
+++ /dev/null\n\
@@ -1,1 +0,0 @@\n\
-gone\n\
\\ No newline at end of file\n";

#[test]
fn unified_text_gives_drawn_lines_in_file_order() {
    const CHANGED_PATH: &[u8] = b"src/io/uring.c";
    const DRAWN: &[DiffLine<'_>] = &[
        DiffLine::Hunk { path: CHANGED_PATH, line: Some(210) },
        DiffLine::Context { line: 210, text: b"x" },
        DiffLine::Added { line: 211, text: b"y" },
        DiffLine::Removed { text: b"z" },
        DiffLine::Removed { text: b"-- a/not-a-file-header" },
        DiffLine::Added { line: 212, text: b"++ b/not-a-file-header" },
        DiffLine::Added { line: 213, text: b"" },
        DiffLine::Context { line: 214, text: b"w" },
        DiffLine::Added { line: 215, text: b"last" },
        DiffLine::Hunk { path: CHANGED_PATH, line: Some(404) },
        DiffLine::Removed { text: b"before" },
        DiffLine::Added { line: 404, text: b"after" },
        DiffLine::Hunk { path: b"new file", line: Some(1) },
        DiffLine::Added { line: 1, text: b"\xff" },
        DiffLine::Hunk { path: b"removed", line: None },
        DiffLine::Removed { text: b"gone" },
    ];
    // The writer can cut immediately after a hunk header, before its body.
    let before_removed_body = CHANGES.strip_suffix(b"-gone\n\\ No newline at end of file\n").expect("removed body");
    let (_, before_last_line) = DRAWN.split_last().expect("drawn lines end with the removed line");
    for (label, input, want) in [
        ("complete", CHANGES, DRAWN),
        ("cut at a whole line", before_removed_body, before_last_line),
        ("empty", b"", &[]),
    ] {
        assert_eq!(&*diff_lines(input), want, "{label}");
    }
}

#[test]
fn malformed_text_leaves_only_the_lines_before_it() {
    const FIRST: &[u8] = b"--- /dev/null\n+++ b/first\n@@ -0,0 +1,1 @@\n+one\n";
    const NEXT: &[u8] = b"--- /dev/null\n+++ b/next\n@@ -0,0 +1,1 @@\n+two\n";
    const FIRST_DRAWN: &[DiffLine<'_>] =
        &[DiffLine::Hunk { path: b"first", line: Some(1) }, DiffLine::Added { line: 1, text: b"one" }];
    // Room for both valid file diffs and the longest malformed fixture.
    const FIXTURE_BYTES: u32 = 256;
    let malformed: &[&[u8]] = &[
        b"stray\n",
        b"+outside a hunk\n",
        b"--- wrong old side\n+++ b/other\n",
        b"--- a/other\n+++ wrong new side\n",
        b"@@ -?,1 +2,1 @@\n",
        b"@@ -1,? +2,1 @@\n",
        b"@@ -1,1 +?,1 @@\n",
        b"@@ -1,1 +2,? @@\n",
        b"@@ -1,1 +4294967296,1 @@\n",
        b"@@ -1,1 +2,1 @\n",
    ];
    for &bad in malformed {
        let mut input = skein_lib::Buffer::with_capacity(FIXTURE_BYTES);
        for part in [FIRST, bad, NEXT] {
            input.put(part).expect("the fixture fits");
        }
        assert_eq!(&*diff_lines(input.as_slice()), FIRST_DRAWN, "{bad:?}");
    }
}

#[test]
fn numbering_stops_before_a_line_number_would_overflow() {
    const INPUT: &[u8] = b"--- /dev/null\n+++ b/edge\n@@ -0,0 +4294967295,2 @@\n+last\n+overflow\n";
    assert_eq!(
        &*diff_lines(INPUT),
        &[DiffLine::Hunk { path: b"edge", line: Some(u32::MAX) }, DiffLine::Added { line: u32::MAX, text: b"last" },],
    );
}
