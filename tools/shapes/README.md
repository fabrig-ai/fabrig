# The shapes reader

## Purpose

`shapes.py` reads a deployment's task activity as completion shapes in the worlds' vocabulary
(`smith/docs/design/testing/shapes.md`), and names the shapes the deployment's runs hit that the
worlds' samples didn't reach, so the user can see which agent behaviour no world exercises. It
runs on the user's word, after landing, never in a plan or a check; its tests read synthetic
pages alone. Its command line and report are [`cli.md`](cli.md).

## Ideas

- **Three inputs:** the vocabulary's file, `smith/testing/smith-shapes/vocabulary.txt`; the
  worlds' shape lines, from text files or JUnit reports the user names; and a deployment's
  activity, read through `temper ctl`: every page of every task active in a window.
- **The vocabulary is the allowlist:** its version names the shapes the reader writes, and a
  word it would write that the vocabulary's line for that field doesn't hold is written
  `unknown`.
- **A sample** is a sweep's header line and its shape lines. Samples of one sweep, from several
  files or test cases, add their cases, shape counts and `beyond`.
- **A completion** is each message the model spoke in a decoded turn row whose time is in the
  window: its calls in block order, or `text` with none.
- **A completion's shape:** each call's tool, answer and references, each reference with its
  class, then the run's `end`, `begin` and `wake`. A tool not among the vocabulary's is
  `delegated`; a call answered `unknown_tool` is `unknown`.
- **A reference's class** comes from the task's own rows before the call: a job issued in this
  attempt, an earlier one or never; a task seen and listed live or ended; a question or a
  message carried by the rows. A path or an offset is always `unknown`, since the activity
  carries no workspace.
- **Whole activity:** every page read, none cut, no turn or input unread. Where the rules give
  `unissued` and the activity isn't whole, the class is `unknown`.
- **Incomplete cases,** counted by why rather than shaped: a task unread, a turn unread or cut,
  an input unread, a page cut (which shapes on, but makes its task's activity not whole).
- **The comparison:** a deployment's shape matches a world's where both have the same calls in
  the same order with the same tools and references, and each answer, class and run word is
  the same or `unknown` on either side. Matching none, it is **missed**; matching only through
  an `unknown`, it is reached through unknown.

## Invariants

- Nothing raw escapes: the report and error lines hold only the vocabulary's version and words,
  counts, the sweeps' names, the reader's own phrases and, in an error line, a `--worlds` path
  and line number the user gave. Never a row, a page, a text, an input, a value, a path or a
  number of the deployment (a task's number included), nor a ctl's output or error. Its test
  fixtures and expected reports hold none either.
- Texts, inputs and numbers are read from a row only while its calls are classed; none is kept
  past the run, and nothing is written to a file.
- A task's activity is read whole, every page, whatever the window: an id issued before the
  window must not read as never issued.
- A ctl read that fails leaves that task unread and counted, and the run goes on; a task list
  that can't be read ends the run with no report.
- The reader never runs a command a page prints: only a page's hex cursor enters its arguments.
- Absence isn't proof: a sample keeps at most its kept shapes, and a nonzero `beyond` says some
  cases reached more, so the report names each sample and its `beyond`.

## Edges

- Reads the vocabulary's file and its form, which `smith-shapes` (`smith/testing/smith-shapes`)
  and `smith/docs/design/testing/shapes.md` own.
- Reads the worlds' `fuzzy shapes:` and `fuzzy shape:` lines, which skein's fuzzy sweeps print
  (`skein/docs/design/testing/sweeps.md`), directly or inside a campaign round's JUnit.
- Reads temper ctl's `task list` and `task activity` pages in their JSON form, and the
  conversation's call answers as jig's activity stores them. The deployment it reaches, and its
  sign-in, are the user's.
- The gate's tooling route runs `test_shapes.py` when the reader changes.

## Decisions

- `unknown` where the activity is silent, never a guess: a wrong class would report as missed a
  shape the worlds reach.
- `unknown` matches either way: the activity carries no workspace, so every shape naming a path
  would otherwise be missed, and the worlds write `unknown` in the run fields.
- A refusal of a delegated tool (`read_task`, `message`, `subscribe`, `mark_read`) is `unknown`:
  its answer is stored as text, and classing it by the product's words would copy those words
  into the reader.
- The activity's pages alone: a cut turn is counted, not read again whole.
- A Python script on the standard library: it reads JSON and JUnit, links no Rust, and the
  vocabulary's file keeps its words one list.

## In the code

`shapes.py`: `Vocabulary` and `Shape` (the words and a shape's text), `read_worlds` (samples),
`task_lists` and `activity` (the ctl reads), `Deployment.shape_task`, `references` and
`run_words` (shaping), `compare` and `report`. `test_shapes.py` serves synthetic task lists and
pages from a fake ctl whose texts carry sentinels.

```sh
python3 -I -B tools/shapes/test_shapes.py
```

## Contracts

- [`cli.md`](cli.md): the command line, its inputs' forms and its report.

## Open questions

None.
