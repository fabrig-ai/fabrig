Contract: how the repository step is run, its names and what its guard prints; `tools/tiers/` (`one_process.py`, `cpu.py`), the pre-push and close planners (`tools/pre-pr/pre_pr.py`, `workspace.py`), the landing gate and whoever edits `tests/boundary/reads-outside.txt` depend on it.

# Running the repository step

What the step checks and why is its map, [`README.md`](README.md).

## How it is run

```sh
cargo nextest run -p fabrig-boundary --test repository
```

Any test runner that runs fabrig-boundary's test target `repository` runs it, from anywhere in
the workspace: it finds the workspace's root itself and reads the tracked tree there. It takes no
arguments of its own; a runner's filter selects its tests by name.

- **Its binary** is `fabrig-boundary::repository`, and one-process places it in the layer
  `repository-step`, which is charged to no budget layer.
- **Each test** is named `FAMILY::NAME`, its family's module and the test's function, and a
  failure is keyed `test fabrig-boundary::repository FAMILY::NAME`, as any test's is. A test keeps
  its name when its rule moves; a rename is a change to this contract.
- **Names callers read:** `outward::no_file_names_the_lab`, whose failure key the pre-push check
  gives its build-free outward scan's failure; and the three tests that compare with the landing's base,
  `client_layouts::client_versions_are_frozen`, `formats::released_format_fixtures_are_frozen` and
  `host_tools::host_tool_contract_history_is_kept`, which the close leaves out by name.
- **`CI_GATE_LANDING_BASE`:** when set, a 40- or 64-digit hexadecimal commit, the base those three
  tests compare with; any other value fails them. Unset, they take a local merge's destination
  where they look for one, else the merge base of `HEAD` with `origin/main`, else `HEAD`, and
  print the base they chose on standard error.

## What it prints

A failing test fails with its findings in its panic message, one per line; a passing test may print
counts on standard error, which no caller reads. The guard, `reads::*`, refuses with these lines,
COUNTS being `tests/boundary/reads-outside.txt`:

- `reads outside: KEY: COUNT, recorded RECORDED (COUNTS)`, for a key above its line or with no
  line (RECORDED `0`), followed by one line `FILE:LINE: PATH` for each of its reads;
- `reads outside: KEY fell to COUNT from RECORDED: write "KEY COUNT" in COUNTS`, for a key below
  its line;
- `reads outside: KEY fell to 0 from RECORDED: remove its line (COUNTS:LINE)`, for a key whose
  reads are gone;
- `COUNTS:LINE: WHY: TEXT`, for a line of the counts file it refuses, WHY one of
  `expected KEY COUNT with a positive count`, `keys must be strictly sorted` and
  `not a package or tracked file that can be counted`.

## The counts file

`tests/boundary/reads-outside.txt`: lines starting `#` are comments; every other line is
`KEY COUNT`, KEY a package's name or a loose Rust file's path from the repository's root, COUNT a
whole number above zero, strictly sorted by KEY. A key with no line has no reads outside its
directory, and fabrig-boundary has none. Each count must equal what the guard counts, so a count
only falls, and its line is lowered or removed in the change that lowers it.
