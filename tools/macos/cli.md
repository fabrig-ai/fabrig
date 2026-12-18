Contract: `macos.py`'s commands, the environment each reads, what each writes and how it exits, and `global-timeouts.toml`'s form; the macOS workflow (`.github/workflows/macos.yml`), and whoever dispatches it or edits the timeouts, depend on it.

# The macOS helper's command line

What the helper is for and why is its map, [`README.md`](README.md).

## Arguments

```sh
python3 -I -B tools/macos/macos.py COMMAND [ARGUMENTS]
```

From the tested checkout's root, but `plan`, which reads only its `--packages` file. PART is one
of `process`, `browser`, `browser-temper`, `skein`, `smith`, `jig`, `temper` or `live`.
`--help` lists the commands.

## Exit codes

- `0`: done; for `verdict`, no failed case.
- `1`: `verdict` found a failed or errored case.
- `2`: a fault: a `macOS fault` error annotation on standard output, naming it. An unknown
  command or argument is argparse's usage error, also 2.

## Shared forms

- **A test id:** `BINARY.TEST`, nextest's binary id and the test's name, split at the first
  `.`. `build.PART` is PART's build probe. An id list (`TESTS`, `IDS`) is one id per line, blank
  lines and repeats dropped.
- **A filterset:** for ids other than probes, `binary_id(=BINARY) & test(=TEST)` joined by
  ` | `.
- **An output** is appended to `GITHUB_OUTPUT` as `NAME<<DELIMITER`, the value, `DELIMITER`,
  with a fresh delimiter each time.
- **An annotation** is a line `::KIND title=TITLE::TEXT` on standard output, `%`, `\r` and `\n`
  escaped (and `:` and `,` in the title).
- **A named command** runs as `$RUN NAME COMMAND...`; its log is `$RUNNER_TEMP/logs/NAME.log`.
  With `MACOS_STARTED` (Unix seconds) and `PART` set, it is stopped 15 minutes before the part's
  bound: 150 minutes for `process`, `browser` and `browser-temper`, 300 for the trees, 60 for
  `live`. A stop at the deadline or on SIGINT or SIGTERM sends the command's process group
  SIGTERM, then SIGKILL after 60 seconds, annotates its log, and is a fault. Without
  `MACOS_STARTED` there is no deadline.

## Commands

- **`plan --packages PATH`:** reads `SET` (`e2e`, `suites`, `all` or `live`), `TESTS` (an id
  list, may be empty) and the tested `packages.toml` at PATH. For every PART it writes the
  outputs `PART` (`true` where the part runs: no ids given, or it holds one) and `PART_ids`
  (its ids, one per line); then `given` (`true` where `TESTS` names an id) and `parts` (a JSON
  list of the parts that run). An id no part of the set holds gets a notice annotation
  `id held by no part`.
- **`filterset`:** prints the filterset of `IDS`.
- **`setup-runner`:** writes the runner script `$RUNNER_TEMP/run` and appends `RUN=...` and
  `MACOS_HELPER=...` (this helper's path) to `GITHUB_ENV`. The runner, given NAME and a command,
  tees its output to NAME's log, annotates a failure with `annotate`, and exits with the
  command's status.
- **`annotate NAME LOG`:** an error annotation `NAME: N failed` holding LOG's failed-test lines
  (nextest's `FAIL`, `SIGSEGV`, `SIGABRT`, `SIGKILL`, `TIMEOUT`, `LEAK-FAIL`) or else its
  `error:` and `warning:` headlines, then up to four annotations of its last 1,200 lines.
- **`install`:** reads `RUNNER_TEMP`, `NEXTEST_VERSION` and `NEXTEST_SHA256`; installs the
  checkout's toolchain with rustup and nextest's universal macOS release into `~/.cargo/bin`,
  checked by its SHA-256 before unpacking.
- **`install-ripgrep`:** reads `RUNNER_TEMP`, `RIPGREP_VERSION` and `RIPGREP_SHA256`;
  downloads ripgrep's `aarch64-apple-darwin` release, checks its SHA-256, unpacks it into
  `$RUNNER_TEMP/ripgrep`, prints its version through `RUN`, and appends its directory to
  `GITHUB_PATH`.
- **`wasm-compiler`:** takes Homebrew's newest installed `llvm` or `llvm@N` (installing `llvm`
  where none is), checks its `clang` lists a `wasm32` target, and appends
  `CC_wasm32_unknown_unknown` and `AR_wasm32_unknown_unknown` to `GITHUB_ENV`.
- **`build PART DESTINATION`:** reads `RUNNER_TEMP`, `RUN`, `IDS`, and the tested
  `tools/tiers/packages.toml`. A pair part builds each pair with `tools/tiers/run TREE TIER --
  --no-run`, and `process` and `live` build `temper-box` too; a tree part builds its packages'
  test binaries and `cargo nextest run --no-run --profile default` over its packages. Each
  command gets a notice counting the dependencies and workspace crates it compiled. Where the
  compiler refuses, it writes DESTINATION as a one-case JUnit red and the outputs
  `build_red=true` and `run_tests=false`; a build that fails otherwise is a fault. After every
  command succeeds it appends `MACOS_BUILT=true` to `GITHUB_ENV` and writes `build_red=false`
  and `run_tests` (`true` where `IDS` is empty or names a test other than a probe).
- **`fetch-forge`:** from `target/debug/temper-box`, initialises a box and prepares and fetches
  forge 1 under `$RUNNER_TEMP/fetch/` (`config`, `data`, `cache`, each 0700), then appends
  `TEMPER_TEST_FORGEJO` and `TEMPER_TEST_FORGEJO_RUNNER`, the fetched binaries, to `GITHUB_ENV`.
- **`run PART DESTINATION`:** reads `RUNNER_TEMP`, `RUN`, `IDS` and `GIVEN` (`true` where ids
  were given). A pair part lists each pair with `cargo nextest list --message-format json`, runs
  it with `tools/tiers/run TREE TIER`, and checks the run complete against the listing; `live`
  runs its ignored stories alone. A tree part runs `tools/tiers/one-process` for the `default`
  and `fuzzy` profiles over its packages, and checks each complete. With ids given, a pair or
  profile they don't select is skipped, and only the given ids run. Writes DESTINATION, the runs'
  JUnit merged. A run exiting other than 0 or 100, or cut short, is a fault.
- **`verdict PART DESTINATION`:** exits 1 where DESTINATION holds a failed or errored case.
- **`build-case PART LOG DESTINATION`:** writes DESTINATION, a JUnit suite named PART with one
  failed case (class `build`), from LOG's `error...:` blocks up to 16 KiB; a fault where LOG has
  no cargo `could not compile` line.
- **`merge DESTINATION [FILE...]`:** writes DESTINATION, the files' suites under one
  `testsuites`, unchanged.
- **`check-one-process DIRECTORY STATUS`:** a fault unless STATUS is 0 or 100, DIRECTORY's
  `run.json` says finished and not starved, its `results.json` has nothing unobserved and no
  test starved or cancelled, and its `junit.xml` is JUnit.
- **`check-nextest LISTING JUNIT STATUS [--run-ignored default|only|all]`:** a fault unless
  STATUS is 0 or 100 and every test LISTING selects under that ignored-test policy appears in
  JUNIT, not skipped.
- **`report DIRECTORY DESTINATION`:** reads `PARTS`, a JSON list of parts; takes each part's
  `DIRECTORY/PART.xml` or `DIRECTORY/part-PART/PART.xml`. A missing one is an error annotation
  `missing part` each, and a fault. Otherwise it writes DESTINATION, a suite per part holding
  its failed and errored cases, and copies each part's file beside it as `PART.xml`.
- **`prune`:** run from the tested checkout before a target cache is saved; reads `cargo
  metadata` and `Cargo.lock` and removes the workspace's own outputs from the target directory,
  keeping the dependencies'. Its metadata query ignores `MACOS_STARTED`. It warns, never fails.

## `global-timeouts.toml`

Beside the helper, read by `run` for pair parts:

```toml
[profile.PROFILE]
global-timeout = "DURATION"
```

The file holds the `profile` table alone, and each of its tables holds `global-timeout` alone;
DURATION is whole seconds or minutes (`[0-9]+[sm]`). Any other form is a fault. PROFILE must be a profile the tested
`.config/nextest.toml` defines with a `global-timeout` of its own, else `run` faults. For a
selected pair whose profile is listed, `run` writes `$RUNNER_TEMP/macos-runs/PROFILE.toml`, the
tested configuration with only that value replaced, and passes it as `--config-file` to both
the listing and the run.
