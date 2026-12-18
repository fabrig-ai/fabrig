Contract: `pre_pr.py`'s command line, environment, exits and outputs, and the `deliver`, `finish` and `close` hooks that run it; temper's worker and hooks (the exit, a close's `result.json`, the git directory's `temper/` files), smith's check handling, agents running the pre-push check (`CODING.md`) and readers of the failures files depend on it.

# The delivery check's command line

What the check does and why is its map, [`README.md`](README.md).

## Arguments

```sh
python3 -I -B tools/pre-pr/pre_pr.py                        # delivery
python3 -I -B tools/pre-pr/pre_pr.py --close [DESTINATION]  # close
```

Run from the checkout's root: the check takes the working directory as the root.

- **No arguments:** delivery mode, the light check.
- **`--close`:** close mode, the goal's checked close. DESTINATION, where given, is a full
  hexadecimal commit id (40 or 64 lowercase digits), recorded as the failures file's
  `requested_destination`; any other DESTINATION breaks the check.
- **Anything else** breaks the check before it reads anything, its line saying `expected no
  arguments or --close [DESTINATION]`.

## Environment

- `TEMPER_CLOSE_REFUSAL`: exactly `3`, in close mode alone, asks for the typed refusal (below).
- `TEMPER_CLOSE_OUTDATED`: exactly `3`, in close mode alone, asks for the outdated finding
  (below), whatever `TEMPER_CLOSE_REFUSAL` holds.
- `TEMPER_CLOSE_RESULT_BYTES`: the refusal's byte bound, a whole decimal number; 512 where it is
  absent, not a whole decimal number, or less than 512.
- `TEMPER_JOB`: a close job's directory. The check reads `request.json` there, where it is a
  version 1 close request (`{"version": 1, "goal": G, "changes": [{"task": T, "landed": B},
  …]}`, those members alone, G and each T positive, each T once), to set its own goal `G` aside
  when it seeks a base without main's counts; and writes `result.json` there (below).
- `PATH`: where it finds no `cargo`, the check adds the user's `~/.cargo/bin` and sets
  `CARGO_HOME` and `RUSTUP_HOME` beside it where they are unset.
- `CARGO_TARGET_DIR` defaults to the root's `target/`, `CARGO_INCREMENTAL` to `0` at close, and
  `TEMPER_INTERNAL_BUNDLE` to `none`; a caller's value is kept. Its tools run with
  `CARGO_NET_OFFLINE=true`, without `TIERS_LEDGER` and without the caller's `GIT_*` variables.

## What it reads of the repository

- **References:** `refs/temper/landing`, else `refs/remotes/origin/main`, and `MERGE_HEAD`, for a
  delivery's base; `refs/temper/counts`, main's published counts, for a close's base and
  budgets; a merge whose message has a `Goal:` trailer naming a goal other than its own marks a
  goal's landing into main, a close's base where it holds no counts. A commit whose subject is
  `Unchecked: work in progress, saved before a question` is stepped past to its first parent.
- **temper's marker,** `temper/reds-wait` at `git rev-parse --git-path temper/reds-wait`, in
  delivery mode alone. Where it is a file, the check writes its results file (below). Where it
  is exactly `temper-reds-wait 1 MS` and a newline, MS from 1 to 600,000, the check waits up to
  MS milliseconds for `temper/reds` to exist.
- **The goal's reds and watched keys,** `temper/reds` and `temper/watch` beside the marker: a
  first line `temper-reds 1` (`temper-watch 1`), then lines `- test BINARY NAME` or `- lint
  PACKAGE CODE FILE`, none ending in whitespace; at most 2,097,152 bytes for reds and 32,975 for
  watch. The check prints `pre-pr: reds: N entries (temper/reds)`, or `pre-pr: reds: none
  (temper/reds malformed at line L)` or `(temper/reds oversized: B bytes)` and takes none; the
  same for `watch`. A missing file is none, with no line. They select nothing: they decide only
  the results file's lines.

## Exit codes

- `0`: passed.
- `1`: refused or broke, in delivery mode, and in close mode unless the environment asks for a
  typed result.
- In close mode with `TEMPER_CLOSE_REFUSAL=3`: `3` refused, its refusal written; `2` broke, or a
  refusal it can't write (no `TEMPER_JOB`, a write that fails).
- In close mode with `TEMPER_CLOSE_OUTDATED=3`: `3` for a close not judged because its `HEAD`
  holds no commit of the counts' window or its ancestry is too incomplete to find one, the
  finding written; `2` where it can't write it.
- An error before the check has a tree to judge, a bad argument included, exits `2` in close
  mode with `TEMPER_CLOSE_REFUSAL=3`, else `1`.

## Standard output

As it goes, a line for each step: `pre-pr: base BASE, NAME: N changed paths`, `pre-pr: selection:
…`, `pre-pr: CHECK …` as a check starts and `pre-pr: CHECK: passed|failed, S s` as it ends,
each command it runs as `pre-pr: LABEL: COMMAND` and `pre-pr: LABEL: exit CODE, S s`, and what
its tools print. A close without
main's counts prints, before any build, `pre-pr: WARNING: budgets not judged at close: main's
counts (refs/temper/counts) are not in this checkout; the landing gate judges them`.

Then the summary, last, at most 8,192 bytes:

- `pre-pr: VERDICT (MODE, base BASE, NAME)`, VERDICT `passed`, `refused` or `broke`, MODE
  `delivery` or `close`, BASE the whole commit id and NAME how it was found: `merge base of
  refs/temper/landing and HEAD` (or of `refs/remotes/origin/main`), `main's newest published
  commit in HEAD` or `main's newest goal landing in HEAD`. Without a base, `(MODE, current
  tree)`. temper reads a red's base from this line.
- `failures: N new, F flakes, I inherited, B broke; every key in FILE`, FILE the mode's failures
  file from the checkout's root; where it could not be written, `…; not written to FILE: ERROR`,
  ERROR the error's first line within 512 bytes.
- `lints: ` and `tests: PACKAGES`, the close's tested packages, cut to keep the lines so far
  within 4,096 bytes, then an empty line.
- Each new failure: its name on a line, then its log's last lines, at most 1,536 bytes, cut at
  a line's start and marked `[… N bytes cut]`; a failure that carries its name alone is that
  line. Then each failure of the check's own, `broke: NAME` and its log. Past 8,192 bytes the
  rest are counted in `[… N more failures]`. A close ends with the first one-line diagnostic
  its new failures carry, where one does.

A failure's name says what failed, within 200 bytes: `format`, `old-forms TREE`, `old-forms
TREE FORM` (an exceeded count), `Python tests SUITE: LINE`, `citations`, `test BINARY NAME`,
a library harness finding as its own words (`NAME builds a unit-test program with no tests: …`),
`budgets`, `journeys`, `path readers`, `test-binaries inventory`, `build check: rustc CODE
FILE:LINE:COL: MESSAGE`, `build: rustc …` and `build fuzzy: rustc …` (one failure for each
compiler error, in rustc's order), `check WHAT` for an error of the check's own.

## Standard error

- **Broke:** the last two lines are `smith-check: not judged` and `pre-pr: broke: ERROR`, the
  latter within 127 bytes and a newline, in every mode and on every way it breaks.
- **A refused close:** the last line names its first new failure within 127 bytes and a newline
  (a compiler error's place and message, a failed case, else the name and its log's first
  line), since a failed job keeps only the last 128 bytes of stderr.

## The failures file

Delivery's `target/temper/pre-pr-light-failures.json`, close's
`target/temper/goal-close-pre-pr.json`, under the checkout's root whatever `CARGO_TARGET_DIR`
is; written whole through a temporary file renamed over it, by every run that prints a summary,
before it. One JSON object in UTF-8, its members before `failures` on the first line, each
failure on a line of its own, `]}` on the last:

```
{"form": "pre-pr-light-failures 1", "tree": "<tree>", "base": "<base>", "cached": false, "verdict": "refused", "counts": {"new": 1, "flake": 0, "inherited": 0, "broke": 0}, "comparison": "changes", "scope": "light", "failures": [
{"class": "new", "name": "test A::rules rule_00", "key": {"kind": "test", "binary": "A::rules", "test": "rule_00"}}
]}
```

- `tree`, the snapshot's tree; `base`, or `null` without one; `cached`, always `false`;
  `verdict` as the summary's; `counts` by class; `comparison`, `changes`, or `tree-only` where
  `base` is `null`.
- `scope` `light` for a delivery. A close's form is `goal-close-pre-pr 1`, `scope` `close`, then
  `goal_head` (its `HEAD`), `destination` (`null`) and `requested_destination` (DESTINATION or
  `null`).
- Each failure: `class` (`new`, `flake`, `inherited` or `broke`), `name` as the summary's, `key`:
  a test's `{"kind": "test", "binary", "test"}`, an exceeded count's `{"kind": "old-forms",
  "tree", "form", "count", "baseline"}` with numbers as numbers, else `null`. A `broke` failure
  has `detail`, its error's first line; a `format` or `budgets` one its log as `detail`; a
  `budgets` one its layers' `figures`. A delivery lists them by class; a close in the order its
  checks found them.

## temper's results file

In delivery mode, where temper's marker is a file, after the summary the check writes
`temper/check-results` at `git rev-parse --git-path temper/check-results`, through a temporary
file renamed over it:

```
temper-check 1
check TREE BASE VERDICT
passed test BINARY NAME
failed test BINARY NAME
```

BASE is `-` without one; VERDICT `passed` or `refused`. Then, in key order, one line for each
`- test` entry of `temper/reds` or `temper/watch` whose test the run observed. A check that
broke writes none and removes one left there.

## A close's result

A close job's result is `$TEMPER_JOB/result.json`. The close hook writes `{"settled":[]}` and a
newline there first; the check replaces it, written whole through a temporary file renamed over
it, with compact JSON (`,` and `:` without spaces, ASCII escapes, members in the order shown) and
a newline:

- **The typed refusal,** with `TEMPER_CLOSE_REFUSAL=3`, once the failures file and summary are
  out: `{"refused":{"head":H,"tree":T,"base":B,"counts":C,"failures":[NAME],"more":N}}`. H is the
  checkout's `HEAD`, T and B the failures file's tree and base (B `null` without one), C the
  commit `refs/temper/counts` named where the check read main's counts, else `null`; each NAME a
  new failure's name, in the failures file's order. The whole is at most
  `TEMPER_CLOSE_RESULT_BYTES` bytes: the names that fit are kept whole, in order, the rest
  counted in `more`, which is absent when none is left out.
- **The outdated finding,** with `TEMPER_CLOSE_OUTDATED=3`:
  `{"outdated":{"head":H,"why":W}}`, W `window` where `HEAD` holds no commit of the counts'
  window, `ancestry` where its history is too incomplete to find one.

A close that passes, or that breaks without a finding, leaves the hook's result as it is.

## The hooks

- **`.temper/hooks/deliver`,** and `finish`, a link to it: takes no arguments and runs
  `python3 -I -B tools/pre-pr/pre_pr.py` from the repository root. Exit 0 passes; any other
  refuses the delivery.
- **`.temper/hooks/close`:** called from the job's directory as `close REQUEST`, it changes to
  the repository root and, where `TEMPER_JOB` is set, writes `{"settled":[]}` and a newline to
  `$TEMPER_JOB/result.json`: a close settles no status. A result it cannot write exits 1 without
  checking. It then runs `python3 -I -B tools/pre-pr/pre_pr.py --close`, whose exit, as *Exit
  codes* gives it, is the hook's: 0 passed; 1 refused or broke; and where the environment asks
  for a typed result, 3 for a typed refusal or an outdated finding and 2 if not judged.
- A delivery that changes a hook, `.temper/hooks/warm` or `.temper/hooks/config.toml` runs the
  checker's own tests.
