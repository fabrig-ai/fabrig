# Test tiers

## Purpose

`tools/tiers/` runs fabrig's test suites beyond a plain `cargo nextest run` and judges what they cost. It serves the gate and the delivery check (the focused and fuzzy suites, measured and held to their budgets), the after-landing tier (the slow pairs), the daily campaigns (fuzzy sweeps on fresh seeds), and a person running tests by hand. Its command lines, files and lines are the contract [`cli.md`](cli.md).

## Ideas

- **A pair** is a nextest profile whose name holds a hyphen, `TIER-TREE`, in `.config/nextest.toml`. `run TREE TIER` builds its prerequisites (browser bundles from `bundles.toml`, other packages' binaries from `packages.toml`) and runs nextest over the pair's packages. Plain commands by default; `TIERS_WRAPPER` prefixes every build and nextest command, `TIERS_DISK_BYTES` waits for disk before each.
- **Two collectors.** Nextest's path (`run --cpu`, `cpu-run`) wraps each attempt in `cpu-wrapper.c`, a static C supervisor that sums its CPU from `wait4` and settles its descendants. The one-process mode (`one-process`, body in `one_process.py`) lets nextest select and build, then runs each binary's selected tests in one process, binaries in parallel lanes, and measures CPU per process only.
- **A layer** is a tier of the strategy's pyramid (`layers.toml`'s `layers` list, bottom first). Every test binary has one: by rule (a crate's own tests are `step`; packages outside the trees are the repository's `checks`) or by its line in `layers.toml`.
- **Budgets by layer** (`budgets.toml`'s `gate` tables, read by `cpu.py`'s `budgets()`): for each suite, tree and layer, a CPU ceiling and, where set, an instruction ceiling and the user's accepted level; per-test references; moves down between layers; the user's reason lines.
- **Instructions** are a process's retired user-space instructions, from a hardware counter opened before it runs. Same work, same count, busy machine or quiet, where CPU swings; a layer with an instruction ceiling is judged by them.
- **The ledger** is main's figures for one suite: each binary's last CPU figures and counts, each test's walls and CPU alone, each layer's held state. Every run writes `ledger.json`, the given ledger with its own figures folded in; the gate's runner keeps the landed one and passes it back as `--ledger`.
- **A partial run judged whole:** with a ledger, a layer's figure is the measured binaries plus main's figures for the rest, and a change is red when it takes the layer over its held budget or grows it past its allowance.
- **A test's reference:** a new or flagged test runs alone after the suite, its CPU that process's less its binary's empty run; past its limit it is red with `--gate`. The base's figure comes from `one-process --alone` at the base.
- **A campaign** (`campaign`) runs rounds of a tree's `campaign-TREE` pair with fresh seeds, replays each failing case alone, groups findings by signature, and marks each one the last campaign also had.
- **Results** (`results.py`) merge a tier's per-suite JUnit files into one file of each case's outcome, for temper to read after landing.

## Invariants

- CPU is never split among a shared process's tests: a test's CPU is null unless it ran alone.
- A failure stays red: a test with a result keeps libtest's word; a crash, a forced kill or a cancellation never turns a reported failure into a pass.
- A test the run never reached is unobserved, never passed.
- A starved run (past its wall) is a warning, never a failure; a budget it passes is passed, one it stays under unproven.
- One-process leaves out layers only after nextest's selection, never by a filter of its own; an unplaced binary always runs.
- A run judges only the layers it ran.
- Every figure in `budgets.toml` is the user's: the gate refuses a change that raises one or adds a reason line, unless the change touches that file alone.
- Every budget red ends with one repair line, `cpu.py`'s `REPAIR_LINE`, sending the repair to the testing strategy.
- Only the outermost entry point takes `TIERS_HOLD`, once for the whole run.
- Run directories are fresh and private (mode 0700); a reader never writes into one.

## Edges

- **Reads:** `.config/nextest.toml` (pairs, profiles, overrides), the gate's walls file given as `--walls`, `cargo metadata` and nextest's JSON listing, skein's sweep lines in test output, the `skein-world: starved:` line, the check counts kits write to `TIERS_CHECKS_FILE`, and main's published counts at `refs/temper/counts`.
- **Read by:** the gate (`.config/gate/README.md`) runs `one-process`, `cpu-summary`, `figures.py` and `build-profile-targets`; its runner, outside this repository, keeps the ledgers and runs `counts.py export`. The delivery check (`tools/pre-pr/`) runs `one-process` and loads `cpu.py`. `tests/boundary/` holds `layers.toml` and `packages.toml` to the workspace and the profiles. `tools/macos/` runs `run` and `one-process` and reads `packages.toml`. `.forgejo/workflows/tier-main.yml` uploads `results.xml`, which temper reads.
- **Rules from:** `skein/docs/foundation/testing-strategy.md` (the tiers, the budgets' owner, the repair's three questions).

## Decisions

- Process CPU from `wait4` alone, no `/proc` sampling: the kernel's times tick at 10 ms and libtest reports late, so no outer runner can divide a process.
- One process per binary for the gate's suites: a process costs milliseconds before a test checks anything.
- Nextest selects and builds for one-process: the caller's filters and configuration mean what they mean under nextest; where the caller gives no filter, disagreeing with nextest's default filter refuses the run.
- Layers left out after selection, not by filter: nextest joins two `-E` filters by `or`, so an added filter would widen the caller's.
- Build the whole selection, not only what a profile can select: proving the narrower build cost 77 s against a 4 s listing (the user, 2026-12-01).
- The CPU wrapper is static C: direct `wait4`, `prctl` and signals, with no interpreter or loader start-up in each attempt.
- A forced kill goes to the command's whole session: nextest gives each test a group of its own.
- The head's figure alone is the lowest of its runs, the base's the highest of three: noise counts for the test, never against it.
- Instruction ceilings where set, CPU elsewhere: counts don't swing with load; layers without counts fall back to CPU as warnings.
- The ledger lives with the gate's runner, not in the repository: it changes at every landing.
- `--last` reads the last campaign's `campaign.json` alone: a campaign keeps one checkout and one build (the user, 2026-11-27).
- `test` is shell and its budget lines awk: a run by name pays for no Python.
- `run` and `cpu-run` take no hold: nothing has needed one through them yet.

## In the code

- `run`: pairs, prerequisites, `--verify`, `--cpu`; its helpers (`hold`, `command_prefix`, `target_directory`, `wait_for_disk`) are loaded by the other entry points.
- `cpu.py`, loaded with `runpy`: `budgets`, `prepare`, `execute`, `execute_one_process`, `ledger`, `summary`, `print_summary`, `REPAIR_LINE`.
- `one_process.py`: listing, plan, lanes, outcomes, references, `--again` and `--alone`.
- `cpu-wrapper.c` (attempts and suites), `count-runner.c` (counts under `test`), `budget-lines.awk`.
- `campaign`, `figures.py`, `counts.py`, `results.py`, `cpu-run`, `cpu-summary`, `build-profile-targets`, `test`.
- Tables: `budgets.toml`, `layers.toml`, `packages.toml`, `bundles.toml`; their forms are their readers'.
- Tests: `test_*.py`, run as `python3 -I -B tools/tiers/test_NAME.py`, over `fixtures/`.

## Contracts

- [`cli.md`](cli.md): the commands, their exit statuses, the environment they read, and the files and lines callers read.

## Open questions

- The work asked for and not built, and the questions awaiting the user, are in [`../unbuilt.md`](../unbuilt.md).
