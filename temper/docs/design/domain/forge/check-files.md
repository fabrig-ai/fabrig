Contract: the files temper's worker writes in a run's git directory for a project's delivery check (`temper/reds`, `temper/watch`, `temper/reds-wait`, `temper/rerun`) and the results file the check writes back (`temper/check-results`); a project's check, the reference's [`tools/pre-pr/cli.md`](../../../../../tools/pre-pr/cli.md) among them, and temper's worker depend on it.

# The check's files

How a delivery's check learns the reds of the goal it lands into, and reports what it passed, failed and found flaky. The reds themselves are the forge's map's, [`README.md`](README.md).

## 1. What the worker writes

- **In each writable repository of the run's checkout with a pin,**
  `refs/temper/landing` (`../worker/README.md`, *The landing pin*),
  the worker finds the check's base as the check does before stepping
  past unchecked saves (`../../../../../tools/pre-pr/cli.md`), in its
  own git directory, whose HEAD and pin the run's holds too
  (`../../protocol/README.md`):
  `git merge-base refs/temper/landing HEAD`, with `MERGE_HEAD` as a third
  where a merge is in progress, the first it prints. It keeps each red
  whose head is an ancestor of that base or is that base
  (`git merge-base --is-ancestor HEAD_OF_RED BASE`). A head the checkout
  doesn't have is not contained; with no base, it keeps none.
- **`temper/reds`,** at `git rev-parse --git-path temper/reds` in that
  repository, the run's `.git/temper/reds`, which the worker writes by that
  path, never asking git: the line `temper-reds 1`, then one line `- KEY` for each red
  it kept, in key order, each key once; every line ends with a line
  feed. A file of the header alone is no reds. It is written to
  `temper/reds.tmp` beside it and renamed over it, so the check reads a
  whole file or none.
- **`temper/watch`,** beside it and of its form, its header `temper-watch
  1`: the keys the answer names to watch (the engine's answer), each once, in key order,
  written before `temper/reds` in each such repository, so a check that
  finds `temper/reds` finds it too. The check reports each it selected as
  it reports a red's key (3), and judges it as any test of the change:
  a watched key is a flake's, counted on its rate
  (`../README.md`), never inherited. Removed when
  `temper/reds` is (2).
- **`temper/reds-wait`,** beside it: the line `temper-reds-wait 1 MS`,
  MS the decimal milliseconds the check waits for `temper/reds` at its
  start, `checkout.reds_read_ms` plus 1,000. The worker writes it in each
  such repository at prepare, so a check knows the file is coming.
- **`temper/rerun`,** beside it: the line `temper-rerun 1 N`, N in
  decimal, the most failing tests' processes the check runs again after
  its run (3): the worker's `checkout.rerun_processes`, or the bound
  the run's or job's items carry from its project's `flakes` where it is
  lower (`README.md`): 0 for `none`, N for `rerun N`. Items that
  carry none, a project's with `flakes` unset or a previous build
  engine's, leave the worker's own. Written at prepare with the marker,
  written to `temper/rerun.tmp` and renamed; a check that finds none
  runs nothing again.
- **The bound on the wire:** `temper-worker-wire`'s `Items` gains
  `rerun`, an `option u32` defaulting to none, set by the engine only
  for a project whose `flakes` is set. A worker whose layout lacks it
  can't keep a set bound, so a run or job that carries one waits for a
  worker of this build, as a close's typed refusal does
  (`../../protocol/README.md`); a project with `flakes` unset runs
  anywhere.

## 2. When

- **At prepare:** the worker removes `temper/reds` and
  `temper/check-results`, and writes `temper/reds-wait` and
  `temper/rerun`.
- **At each check's start,** when the run tells its host its checks are
  starting (smith's `domain/README.md`, the `long` of a check): the
  worker removes `temper/reds` and `temper/check-results`, asks the engine for the goal's reds,
  and, with an answer within
  `checkout.reds_read_ms`, writes the file in each repository (1).
  An ask that fails or isn't answered in time writes nothing, and the
  check waits out its bound and judges with no reds. Every check starts
  afresh: a refused check, one run again for time and the check before
  a `finish` each read the reds as they are then, so a red recorded while
  the change waits on a question counts at its next check.
- **At each check's end,** when the run tells its host its checks ended,
  passed or refused: the worker removes `temper/reds`, so the next check
  waits for a file of its own, and reads and reports
  `temper/check-results` to the engine. An answer that comes after its check
  ended, or after another check started, is dropped.
- **Why the check waits:** smith starts the check before it tells its
  host, and waits for nothing from it (smith's `domain/README.md`), so
  the worker's file can only follow the check's start. The check, finding
  the marker, waits for the file (`../../../../../tools/pre-pr/cli.md`),
  and the file it reads is the one written for it.

## 3. The results file

The check's contract with the worker, as `temper/reds` is the worker's
with the check. The reference's check writes it as
`../../../../../tools/pre-pr/cli.md` says.

- **Where and when:** `temper/check-results`, at `git rev-parse
  --git-path temper/check-results`, written by the check at its end,
  passed or refused, to `temper/check-results.tmp` beside it and renamed,
  so the worker reads a whole file or none. A check writes it only where
  it found temper's marker `temper/reds-wait` (1): a checkout outside
  temper gets none. A cache hit writes none, nor does a check stopped
  before its end.
- **Its form,** each line ending with a line feed:
  - `temper-check 1`;
  - `check TREE BASE VERDICT`: TREE the tree it checked and BASE its
    base, each 40 or 64 lowercase hexadecimal digits, BASE `-` where it
    had none; VERDICT `passed` or `refused`, as its exit says;
  - `passed KEY`: an entry of `temper/reds` or `temper/watch` its run
    selected and that passed outright: not ignored, starved, cancelled or
    unobserved, and not passing only when its process ran again;
  - `failed KEY`: an entry of `temper/reds` or `temper/watch` its run
    selected that failed, a red's inherited as it was;
  - `flake KEY`: a test that failed in its run and passed when its
    process ran again (the reference's,
    `../../../../../tools/pre-pr/cli.md`), then its log under load,
    each line of it as `| TEXT`, an empty one as `|`, at most 1,536 bytes
    of text.

  The `passed` and `failed` lines come in key order, a key once and
  never in both; the `flake` lines after them, in the order the check ran
  them again, a key once, at most `temper/rerun`'s N. A key is the
  check's form of an entry, `test <binary id> <name>` or
  `lint <package> <code> <file>`, at most 512 bytes.
- **Bounded:** at most 262,144 bytes. The worker reads a file past it,
  or one with any other line (a wrong header or check line, an unknown
  word, a key past 512 bytes or on two lines, a `|` line not after a
  `flake`), as malformed, and reports nothing of it.
