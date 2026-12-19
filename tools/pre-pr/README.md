# The delivery check

## Purpose

`pre_pr.py` is fabrig's project check. temper's `deliver` and `finish` hooks run it on a
worker's checkout before a push, and an agent runs it by hand before pushing (`CODING.md`).
The `close` hook no longer runs it: it runs the gate's Clippy (`.config/gate/README.md`). It judges what a
change changed against its base, from the checkout alone, so that what the landing's gate would
refuse is caught before the push, at a fraction of the gate's cost. Its command line, outputs
and the hooks' contract are [`cli.md`](cli.md).

## Ideas

- **Two modes.** *Delivery*, with no arguments: light checks, no Rust compiled. *Close*,
  `--close`: the goal's whole change, built and tested warm in the goal's own checkout.
- **The snapshot:** the checkout's present files, committed, staged, unstaged or new, ignored
  ones left out unless tracked, written to a private index and object store. It starts from
  the checkout's own index, so only changed files are hashed. Its tree id names what was
  judged; the check takes it again at the end and breaks if the checkout moved.
- **The base.** A delivery's is the merge base of `refs/temper/landing` (the worker's pin; else
  `refs/remotes/origin/main`) with `HEAD` and any `MERGE_HEAD`, stepped past temper's
  unchecked saves along first parents, so a resumed run's saved edits are checked. A close's
  is main as the goal last merged it: the newest of main's published commits
  (`refs/temper/counts`) that `HEAD` holds, else the newest landing of another goal into main
  that `HEAD` holds.
- **Changed paths:** those whose contents differ from the base, and new untracked files; a
  file whose stat data alone moved is no change. Every check selects from them; no mode checks
  the whole tree.
- **Prose and code.** Markdown anywhere and files under a `docs/` directory are prose. Prose
  reaches tests only where `.config/gate/read-by-tests.txt` or `.config/fixture-readers.toml`
  declares a reader of it.
- **A delivery's checks:** formatting of the packages owning changed Rust or manifests (the
  whole workspace for a toolchain, rustfmt or root manifest change), whose refusal ends the run;
  the old-form counts of each tree touched; the checker's own suite when it or a hook changed;
  citations, which read the maps and contracts, on any change; outward names on the changed
  paths (every file when the outward tool changed); the library test harnesses; the budget
  tables when they changed; and the journey files' single writer.
- **A close's selection:** the packages owning a changed code input and their direct
  dependents, the binaries the gate declares as readers of a changed path, the repository step
  whenever anything is selected, and the packages a shared input (the lock, the root manifest,
  Cargo or nextest configuration) changes, or every package where that can't be told. It runs
  the delivery's checks, the sibling Python suites of changed Python files, helper builds,
  `cargo check` of selected crates without tests, then `tools/tiers/one-process` with the
  focused profile and then the fuzzy one, and last the budgets against main's counts.
- **Three verdicts:** *refused* where any failure is the candidate's; *broke* where none is but
  the check met an error of its own or a checkout it can't judge; *passed* otherwise. Refused
  always means judged.
- **Every key kept:** each run writes every failure, with its structured key, to its mode's
  failures file before the bounded summary prints.

## Invariants

- Offline: the check uses only the checkout's files, its git directory's history and
  references, and the programs and build caches its environment gives it. Its git runs with no
  transport and no lazy fetch, its cargo offline; a need for more is a bug in the check, never
  a fetch.
- It writes nothing the checkout tracks, moves no reference and leaves the checkout's index as
  it is. It writes its failures file under `target/temper/`, temper's results file in the git
  directory, and at a close the job's `result.json`.
- No base, no judgement: outside a git checkout, without a base reference, or at a close whose
  base is `HEAD`, the check breaks and checks nothing.
- A delivery compiles no Rust; a close alone builds and tests.
- A failure is judged as it ran: no process runs again, nothing is built at the base, and no
  failure passes as inherited or a flake (both classes stay in the forms, at zero).
- A close names every failure: nothing it finds stops the checks after it, and a build failure
  leaves out only the packages that can't build. Budgets are judged on a whole pass alone, and
  warn rather than refuse for now (`CLOSE_BUDGETS_WARN`).
- Every run that prints a summary writes its failures file first; a run stopped before leaves
  the last completed run's file.

## Edges

- **temper** calls the hooks and pins `refs/temper/landing`; it publishes `refs/temper/counts`,
  writes the goal's reds and watched keys beside its marker in the git directory, and reads the
  check's results file, a close's typed refusal or outdated finding, and the exit (`cli.md`).
- **smith** reads the `smith-check: not judged` line to tell a check that broke from one that
  refused.
- **`tools/tiers`:** `one-process` runs the tests, `counts.py` reads main's counts, `cpu.py`
  judges and validates budgets, `layers.toml` and `packages.toml` name layers and helper
  binaries.
- **Other checks it runs:** `tools/citations`, `tools/outward`, each tree's
  `scripts/old_forms.py`, and the repository step in `tests/boundary`, whose three cases that
  read landed files run at landing alone.
- **The landing's gate** (`.forgejo/scripts/gate_scope.py`) loads `pre_pr.py` as a library for
  `test_input_globs`, `code_inputs` and `metadata`, and runs `test_pre_pr.py` when the checker
  or a hook changes.

## Decisions

- Delivery light, close heavy: builds and tests run once per goal, on what the goal
  assembled, so each delivery stays fast; the landing's gate still runs everything.
- Nothing at the base: a failure is the change's, so a failing delivery costs no base build.
- A close runs whole, without `--fail-fast`, so that one repair takes every failure; closes
  that stopped at the first failure were repaired one red at a time. One flag undoes it.
- Without main's counts, close is relaxed, not broken: it takes its base from the goal's
  history and leaves the budgets to the gate. Counts it holds but can't judge by break it, or
  become an outdated finding where the job asks, never a refusal, since a refusal holds until
  the branch moves.
- The failures file lives under `target/temper/`, not the git directory: an agent's `read`
  refuses any path with a `.git` part, and smith keeps that guard.
- The summary puts what must never be lost first, within its own caps, since a host may keep
  only a prefix of the output; each compiler error is named so one repair takes them all.
- `finish` is a link to `deliver`: one check for both.

## In the code

`pre_pr.py`: `main` and `check` (the modes), `scope_base`, `change_base` and `changed_paths`
(the base and what changed), `snapshot`, `workspace_checks` (what runs), `finish`, `summary`,
`failure_file` and `check_results` (the outputs). `workspace.py`: `package_plan` and
`rust_commands`, a close's selection and commands. `test_pre_pr.py` runs them on fakes and
scratch repositories:

```sh
python3 -I -B tools/pre-pr/test_pre_pr.py
```

## Contracts

- [`cli.md`](cli.md): the command line, its environment, exits and outputs, and the `deliver`
  and `finish` hooks.

## Open questions

- The tools' unbuilt work, this check's among it: [`../unbuilt.md`](../unbuilt.md).
