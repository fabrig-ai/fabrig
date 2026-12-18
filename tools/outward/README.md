# The outward scan

## Purpose

fabrig names nothing of whoever runs its development: no repository, tool, machine or session
of that lab (`AGENTS.md`). Two checks hold the rule with one list of names: the Rust test
`outward::no_file_names_the_lab` in `tests/boundary/tests/repository/outward.rs` (package
`fabrig-boundary`), which the gate and every delivery that builds run, and the text check
`outward.py` here, which builds nothing, for a delivery that changes only prose. Its command
line and the list's form are [`cli.md`](cli.md).

This map spells no name: the list is the only place that does, beside the Rust test's and the
fixtures' cases.

## Ideas

- **One list,** `names.txt`: each name with what its ends need, a word boundary or digits. Both
  checks read it whole and neither keeps a name of its own. The list's order is the matching's:
  at a place on a line the first entry that matches wins.
- **One scan:** the files git lists, read as text, the same files left out (the list, the
  Rust test's and the fixtures' own sources, a plan's transient files, binary files), a name
  found the same way on each line, ASCII case-insensitively, names on a line never
  overlapping. A symlink's text is its target's path as git stores it.
- **One verdict:** the same failure text in both, file by file in byte order of their paths,
  line by line, each name as the line spells it. The text check prints it and exits 1; the
  Rust test fails with it.
- **A prefilter** derived from the list at run time skips a file that holds no entry's whole
  name, case folded; it is never a second list. In the text check it is the alternation of
  the list's names.
- **A whole scan or a given set:** with no argument the text check scans every file git
  lists, as the environment's index gives them; with `--paths0` it scans the paths given on
  its input, which is how the pre-push check scans a delivery's changed files.

## Invariants

- The two checks agree: on one repository they give one verdict, byte for byte. A test of the
  boundary crate runs the text check on a scratch repository and compares.
- A file that can't be read, a path that isn't UTF-8, a path that is neither a file nor a
  symlink, or a malformed list is an error, never a skip.
- The scan writes nothing and reads only the list and the scanned files; the list is read from
  the tool's own directory, whatever repository is scanned.
- The scan's cost is a few operations per byte read: the Rust test's scan of the whole tree
  stays a small part of the repository checks' CPU budget.

## Edges

- `AGENTS.md` states the rule; this tool and the Rust test enforce it.
- The Rust side lives in `tests/boundary/` (`src/outward.rs`, `tests/outward.rs`,
  `tests/repository/outward.rs`); it reads `names.txt` and runs `outward.py` to compare.
- The pre-push check (`tools/pre-pr/pre_pr.py`) runs `outward.py`, whole or with `--paths0`,
  on a delivery that builds nothing, and reads exit 1 as the Rust test's failure.

## Decisions

- One list read by both checks, not a list in each: the Rust test's fixed table, its special
  case for digits and its hard-coded prefilter gave way to it, so the two can't drift.
- A text check beside the Rust test, not instead of it: the suites keep the Rust test; the
  text check exists for deliveries that build nothing.
- Read every listed file whole rather than only changed lines, so a whole scan and the Rust
  verdict are one.
- A prefilter of a few leading bytes per name was turned down: short prefixes are common in
  prose and code and pass most lines on to the matching.

## In the code

`outward.py`: `names` (the list, compiled in its order, with the prefilter), `left_out`,
`scan`, `main`. The Rust twin is `tests/boundary/src/outward.rs`.

```sh
python3 -I -B tools/outward/outward.py
```

## Contracts

- [`cli.md`](cli.md): the command line, its output and `names.txt`'s form.

## Open questions

None.
