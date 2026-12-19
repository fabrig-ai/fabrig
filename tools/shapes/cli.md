Contract: `shapes.py`'s command line, the forms of the worlds' lines it reads, its report and its exit; the user who runs it against a deployment, and the worlds whose sweeps print the lines it reads, depend on it.

# The shapes reader's command line

What the reader does and why is its map, [`README.md`](README.md).

## Arguments

```sh
python3 -I -B tools/shapes/shapes.py --project NAME [--project NAME ...] --from TIME --to TIME --worlds PATH [--worlds PATH ...] [--ctl COMMAND]
```

From the repository root. Options are not abbreviated.

- **`--project NAME`:** a project of the deployment, non-empty; repeated for several.
- **`--from TIME`, `--to TIME`:** UTC, `YYYY-MM-DDTHH:MM:SSZ`, `--from` before `--to`. The
  window is `[from, to)`. A task is read when its last activity is at or after `from`; a
  completion is shaped when its turn row's time is in the window.
- **`--worlds PATH`:** a file holding worlds' shape lines; repeated for several.
- **`--ctl COMMAND`:** the command that runs temper's ctl, split as shell words, `temper ctl`
  when omitted. The reader adds each read's arguments after it: `task list --project NAME
  [--ended] [--after CURSOR] --json` and `task activity TASK [--before CURSOR] --json`.

## Exit codes

- `0`: the report printed on standard output.
- `1`: no report; one line on standard error, `shapes: WHY`.
- `2`: a usage error: the usage on standard error, then `shapes: invalid arguments`.

WHY is one of the reader's own phrases, never the deployment's text:

- `vocabulary unreadable`, `vocabulary not in form`;
- `PATH: worlds file unreadable`, `PATH: worlds JUnit not in form`;
- `PATH:LINE: worlds header not in form`, `PATH:LINE: worlds shape not in form`;
- `PATH:LINE: worlds version VERSION, expected VERSION`;
- `no worlds sample`;
- `task list unreadable`.

PATH is the `--worlds` path as given, its unprintable characters escaped.

## The vocabulary

Read from `smith/testing/smith-shapes/vocabulary.txt`, in the form `smith/docs/design/testing/shapes.md`
gives: ASCII, a version line `NAME/N`, then one line each for `tool`, `answer`, `reference`,
`class`, `end`, `begin` and `wake`, in that order, each its field's name and its words,
space-separated, ending with a line feed. Each field but `reference` holds `unknown`;
`reference` is exactly `path offset job task question message`. Another form is refused.

## A worlds file

A text file of lines, or a JUnit report (one whose text starts `<?xml`, `<testsuite` or
`<testsuites`, or whose name ends `.xml`), whose test cases' `system-out` and `system-err` texts
are read as lines. Two kinds of line are read and every other is passed over:

```
fuzzy shapes: SWEEP VERSION cases N distinct D beyond B
fuzzy shape: SWEEP VERSION N SHAPE
```

- SWEEP matches `[A-Za-z0-9_][A-Za-z0-9_.:-]*`; VERSION is the vocabulary's version, and a line
  of another version is refused; N, D and B are unsigned 64-bit decimals.
- A header starts a sample: D is at most 4096, B at most N, and exactly D shape lines of the
  same SWEEP follow it in the same text, each shape once, each N above 0 and at most the
  header's cases.
- SHAPE, 1 to 1024 bytes, is `CALLS end=WORD begin=WORD wake=WORD`. CALLS is `text`, or calls
  joined by `,`, each `TOOL:ANSWER` followed by `:REFERENCE=CLASS` for each reference, in the
  vocabulary's reference order, only `message` repeating. Every word is the vocabulary's.
- Samples of one sweep, across files and test cases, add their cases, shape counts and `beyond`.
  No sample at all is refused.

## The report

Plain text on standard output, never written to a file:

```
shapes: VERSION
deployment: tasks T, turns U, completions C, shaped S
incomplete: task unread A, turn unread B, turn cut D, input unread E, page cut F
worlds: samples K, cases N, shapes M, samples cut P
missed: X shapes in Y completions
N SHAPE
reached through unknown: Z completions
sample SWEEP cases N distinct D beyond B
```

- `tasks` counts the tasks read, `turns` their turn rows in the window, `completions` the
  completions in them, `shaped` those shaped.
- `incomplete`: tasks whose activity couldn't be read; turn rows with no archive or that don't
  decode; decoded turns marked cut; completions with a call whose input isn't a whole JSON
  object; pages marked cut.
- `worlds`: the samples, their cases summed, the distinct shapes across them, and the samples
  whose `beyond` is above 0.
- One `N SHAPE` line for each missed shape, N the completions that hit it, by N falling, then by
  the shape's text.
- One `sample` line for each sweep, by sweep name, with its summed cases, its distinct shapes
  and its summed `beyond`.
