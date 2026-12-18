# macOS dispatch helper

## Purpose

`macos.py` is the helper behind the macOS workflow, `.github/workflows/macos.yml`: it plans which
parts of the tests a dispatch runs, installs and builds each part, runs its tests through the
tested tree's tier tools, tells a compiler red from a fault, and joins the parts' JUnit into one
report. The workflow checks the helper out at the workflow's commit, beside the commit it
tests. temper's design of testing on macOS is
`temper/docs/design/testing/macos.md`; the helper's command line is [`cli.md`](cli.md).

## Ideas

- **Sets, parts and pairs:** a dispatch names a set (`e2e`, `suites`, `all` or `live`); a set
  holds parts, each a job of the workflow; an end-to-end or live part holds pairs, each a
  tree's tier (`browser-jig`, `process-temper`, ...), whose packages the tested tree's
  `tools/tiers/packages.toml` lists. A tree part holds the tree's workspace packages.
- **Test ids:** `BINARY.TEST`, nextest's binary id and test name. A dispatch may name ids; each
  is placed in the part that holds its package, without a build or a listing, and an id no part
  holds gets a notice, not a refusal. `build.PART` is a part's build probe: it runs the part's
  build alone.
- **A red or a fault:** a red is a test that failed, or the compiler refusing (cargo's
  `could not compile`), written as a JUnit case; anything else that goes wrong (a tool missing,
  a run cut short, a report incomplete) is a fault, exit 2 and an error annotation, never
  a red.
- **Completeness:** a nextest run is complete when every test its JSON listing selects, with
  the run's profile, packages, filter and ignored-test policy, appears in its JUnit; a
  one-process run when its `run.json` and `results.json` say it finished with nothing starved,
  cancelled or unobserved. Neither accepts a partial report.
- **The runner,** `RUN`: a script `setup-runner` writes that runs a named command, keeps its log
  under `RUNNER_TEMP/logs/` and annotates a failure with its failed tests or error headlines and
  its output's tail, preserving the command's exit status.
- **The deadline:** with `MACOS_STARTED` and `PART`, each command stops 15 minutes before the
  part's job timeout, so the caches' saves keep their reserve. A stop, by the deadline or by
  SIGINT or SIGTERM, sends the command's process group SIGTERM, then SIGKILL after 60 seconds,
  and is a fault.
- **Global timeouts:** `global-timeouts.toml` overrides a pair's nextest `global-timeout` with a
  figure the user gave for the macOS runner; `run` writes a copy of the tested nextest
  configuration with only that value changed and gives it to both the listing and the run.
- **The report:** one JUnit file of each part's failing cases, after every part's file is
  checked present, with the full part files copied beside it.
- **Pruning the target cache:** before a save, the workspace's own build outputs go and the
  dependencies' stay, even where a restored cache held more.

## Invariants

- The tested checkout is never edited: configuration changes go in copies under `RUNNER_TEMP`.
- Downloads (nextest, ripgrep) are pinned by the workflow's version and SHA-256 and checked
  before they are unpacked.
- `build` marks the part built (`MACOS_BUILT=true`) only after every build command succeeded;
  the workflow saves the target cache under its complete key only then, under a partial key
  for the run and attempt otherwise.
- A browser pair's run that compiles crates is warned about, its verdict unchanged.
- `verdict` fails a part on a failed case only after its file has been uploaded.
- Prune keeps, in each profile's `deps`, `build` and `.fingerprint`, everything but workspace
  packages' and targets' outputs (matched by whole name, an optional sixteen-hex hash and an
  extension, with `-` or `_`); a dependency that shares a workspace name is kept with a warning.
  Outside the profiles it keeps only `.rustc_info.json` and `CACHEDIR.TAG`. Without the
  workspace's names it keeps the dependency areas whole; its failures warn, never fail the save.

## Edges

- `.github/workflows/macos.yml` calls every command and owns the jobs, their timeouts, their
  caches and keys, and the pins (`NEXTEST_VERSION`, `RIPGREP_VERSION` and their digests).
- Reads the tested tree: `tools/tiers/packages.toml`, `tools/tiers/run` and
  `tools/tiers/one-process`, `.config/nextest.toml`, `Cargo.lock`, `rust-toolchain.toml`, and
  `cargo metadata`; `fetch-forge` runs its `target/debug/temper-box`.
- Writes GitHub Actions' files: `GITHUB_OUTPUT`, `GITHUB_ENV`, `GITHUB_PATH`, and workflow
  annotations on standard output.

## Decisions

- Place ids by package, not by listing: the plan job builds nothing.
- Each part builds whole, even a probe, and its pairs run through the tree's own tier tools,
  which own their package selection and prerequisites.
- Completeness from nextest's JSON listing rather than a version-specific global-timeout marker.
- The live job's single shell step doesn't forward cancellation signals to the helper; its
  deadline still holds.
- Only the `temper` part restores and saves the forge fetch cache; `process` and `live` fetch
  into an empty one, and every part's forge configuration and data start empty.

## In the code

`macos.py`: `place` and `filterset` (the plan), `build` and `build_commands`, `run_part` and
`run_arguments`, `check_nextest` and `check_one_process` (completeness), `checked` (the
deadline and stops), `report`, `prune`. `test_macos.py` runs offline: no network or builds,
temporary directories inside the checkout, under 60 seconds.

```sh
python3 -I -B tools/macos/test_macos.py
```

## Contracts

- [`cli.md`](cli.md): the commands, their environment, outputs and exits, and
  `global-timeouts.toml`'s form.

## Open questions

None.
