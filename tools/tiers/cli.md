Contract: the test tiers' command lines, environment, exit statuses, and the files and lines they write; the gate and its runner, the delivery check (`tools/pre-pr/`), the after-landing tier, the macOS workflow (`tools/macos/`), temper's reading of a tier's results, the next campaign, and a person running tests depend on it.

# The test tiers' command lines

What these commands are for, and why they work as they do, is the map, [`README.md`](README.md). Every command runs from the checkout root. A key, a field or a line named here keeps its meaning; one may be added, none removed or changed in meaning. What this page calls "the code's" (a message's wording, a layout for a person) may change.

## The environment

Unset or empty, each of these does nothing, and no default names a tool.

- **`TIERS_WRAPPER`:** a command prefix, split on spaces, put before every Cargo build, `temper/scripts/bundle.sh --playground`, every nextest run and listing, and the `cc` build of the CPU wrapper. `cargo metadata` and the bundle tool the runner runs itself never go through it.
- **`TIERS_DISK_BYTES`:** the free bytes on `/` to wait for before each of those commands, wrapper or not: a low check prints a line, sleeps 60 seconds and checks again, printing again only while disk stays low; there is no timeout. A value that isn't a non-negative integer is a failed disk check.
- **`TIERS_HOLD`:** a command prefix, split as `TIERS_WRAPPER` is, that keeps a run's build directory from being reclaimed for the whole run. Only `one-process` (and fabrig's delivery and close checks) take it; `run`, `cpu-run` and `cpu.py`'s functions take none. Such an entry point:
  1. starts the hold once, before its first cargo command (`cargo metadata` included), as the prefix alone, from the checkout root, in its own process group and session, its stdin a pipe it keeps open, its stdout a pipe, its stderr the entry point's;
  2. waits for the hold's **held line**, its first stdout line that does not start with `waiting`; no cargo runs before it. At the first line that starts with `waiting` it prints `<entry point>: hold: <the line>` and writes `smith-check: waiting` to its stderr; later ones it reads and keeps waiting. After any `waiting` line, the held line or the warning below first writes `smith-check: admitted` to its stderr. The held line prints `<entry point>: hold: held after <S> s`, S the whole seconds since the hold started. A hold that cannot start, exits or closes its stdout before its held line, or gives no line within 60 seconds of its start or of its last `waiting` line, is a warning, `<entry point>: hold: <why>; going on unheld`, never a failure: the hold is killed if alive and the run goes on unheld. The entry point is `one-process` or `pre-pr`;
  3. runs every child with `TIERS_HOLD` removed: one hold per run;
  4. at its end, whatever it ends in, closes the hold's stdin, waits up to 10 seconds for it to exit, then sends it `SIGKILL`.

  **A hold program,** started with no arguments added and without `TIERS_HOLD`: keeps the directory first, then writes one held line, newline-ended and flushed, not starting with `waiting`, within 60 seconds of its start or of its last `waiting` line, and nothing more on stdout; keeps the directory until it reads end of file on stdin, then gives it back and exits within 10 seconds. Its keeping ends too if it is killed by `SIGKILL`, and a signal to the entry point's process group reaches it. It runs no build of its own. A hold that waits for a build place writes `waiting for a build place` (with what it waits behind, if it knows) at once and then at least every 60 seconds, then the held line once it holds the place; it may keep the place to the run's end. The entry point's wait has no bound of its own.

Every child of `run` gets `NEXTEST_DOUBLE_SPAWN=0`; `run`, `cpu-run`, `cpu-summary` and `one-process` set umask 077.

## `run`

```sh
tools/tiers/run [--cpu DIR] TREE TIER [-- NEXTEST_ARGS...]
tools/tiers/run --verify TREE TIER
tools/tiers/run --verify-all
```

- **The pairs** are `.config/nextest.toml`'s profiles whose names hold a hyphen, split at the last hyphen into TIER and TREE. Each has a sorted, unique package list in `tools/tiers/packages.toml` and a `[binaries]` list (below).
- **A run** builds the pair's prerequisites in order, one command at a time, each printed: for a `browser` pair, the tree's bundle (`bundles.toml`, below), and for `browser-temper` then `temper/scripts/bundle.sh --playground --reuse TARGET/temper-playground` with `TEMPER_TEST_PLAYGROUND` set to it; then each `[binaries]` record as `cargo build -p PACKAGE --bin BINARY`, setting its `env` variable, where it has one, to `TARGET/debug/BINARY`. Then it runs `cargo nextest run -p PKG ... --profile TIER-TREE --no-fail-fast NEXTEST_ARGS...`, the packages sorted. Where NEXTEST_ARGS hold `--no-run`, `--no-fail-fast` is left out. TARGET is `cargo metadata`'s `target_directory`.
- **`--cpu DIR`** collects every test attempt's CPU into DIR, empty or new: it builds `tools/tiers/cpu-wrapper.c` as `TARGET/tiers-cpu-wrapper` with `cc -std=c11 -O2 -static -Wall -Wextra -Werror` after the binaries, then runs nextest under it through `cpu.py`'s `prepare` and `execute` (below), with `tools/tiers/budgets.toml`'s limits. NEXTEST_ARGS may not hold `--config-file`, `--profile`, `-P`, `--no-run`, `--stress-count`, `--stress-duration` or `--debugger`. SIGTERM and SIGHUP stop it as an interruption.
- **`--verify TREE TIER`** and **`--verify-all`** build no prerequisite and run no test: for each pair, `cargo nextest list --message-format json --profile TIER-TREE`, first over `--workspace`, then over the pair's `-p` arguments, behind the wrapper; they compare the selected package, binary and test identities and print both counts for every pair, naming each test missing or added by package, binary and name. Both validate `packages.toml`'s lists. Neither takes NEXTEST_ARGS.
- **Exit statuses:** a run returns nextest's status (an empty selection's 4 and a failure's 100 among them), or with `--cpu`, `execute`'s; verification returns 0 where every selection matches and 1 where one differs; 2 for a refused pair, an invalid invocation or configuration, failed metadata, a failed disk check, a command that would not launch or a failed prerequisite, naming the failed step, with no later step started. Nothing is retried.

## `cpu-run`

```sh
tools/tiers/cpu-run --out DIR --suite ID [--wall-hard SECONDS] -- ARGV...
```

Runs ARGV once under the CPU wrapper, building it first, behind `TIERS_WRAPPER`, where it is absent or older than its source; ARGV itself runs as given, with its environment and all three standard streams. ID is nonempty, without NUL; SECONDS finite and positive. It writes the suite's record `DIR/<ID>.json`, ID percent-encoded in UTF-8 but for ASCII letters, digits and `-_.~`; DIR is made with mode 0700 where absent and may hold other suites' records, never this ID's. Exit: the command's status, or its terminating signal reproduced; 2 for a refused invocation, a failed discovery or build, or an existing record, before the command starts; 127 where the command can't launch; 125 for a failure of the collector. With `--wall-hard`, the command runs in a process group of its own and is stopped at the deadline (SIGTERM, then SIGKILL after one second), its record marked `starved`; a caller's own timeout must exceed SECONDS plus six.

## `cpu-summary`

```sh
tools/tiers/cpu-summary DIR [--budgets PATH] [--pair PAIR] [--expect ID ...] [--ledger PATH] [--base DIR] [--gate] [--json]
```

Prints `summary`'s result for the run directory DIR as text, or with `--json` as one JSON object. `--budgets` gives the limits (`budgets()`), `--pair` the pair, `tools` for `cpu-run`'s records with each expected suite named by `--expect`; `--gate` asks for the gate's verdict; `--ledger` names main's ledger for the run's suite; `--base` names the directory `one-process --alone` wrote at the base. Exit: 0 where `over_budget` is empty; 1 where it holds an entry; 2 for invalid input, unverified coverage, or a refused ledger or base, with `cpu-summary: invalid input: WHY` on stderr. It writes nothing.

### The summary

The text's layout is the code's. The JSON object, and `summary`'s dictionary:

| Key | Value |
| --- | --- |
| `pair` | the pair, or `tools` |
| `verdict` | `over budget`, `starved`, `within budget` (the pair has a table) or `no budget set` |
| `failures` | `"BINARY_ID TEST_NAME"` for each test whose failure stands; for tools, `"ID suite"` |
| `over_budget` | one entry for each CPU budget passed, naming its test or suite; with `gate`, each layer with a red finding and each test over its reference; with a ledger, each binary or group that lost checks without a reason. Every entry ends with the repair line on a line of its own |
| `warnings` | one line for each `auto_reap` declaration and each unobserved attempt; in a one-process run, each unplaced binary, each advisory layer comparison, missing-count and drift warnings, and tests over their references without `gate`; with a ledger, each test that swings alone at main, and the notes on missing tests and stale check reasons |
| `checks` | a one-process run's totals by binary and check kind across its suite processes |
| `check_reasons` | a one-process run's applied check reasons, each with the loss it covers |
| `check_moves` | a one-process run's paired tests, each with `from` and `to` objects holding `binary_id` and `test_name` |
| `used_budget_check_reasons` | the budget check reasons the run's ledger fold marks spent |
| `unobserved` | `{binary_id, test_name, attempt}` for each attempt the run never reached; always empty for tools |
| `tests` | for each test: `binary_id`, `test_name`, `attempts`, `cpu_s`, `user_s`, `system_s`, `wall_s`, `starved`, `leaked`, `incomplete` |
| `suite` | the totals: `tests`, `attempts`, `cpu_s`, `user_s`, `system_s`, `wall_s`, `test_wall_s`, `starved`, `starved_run`, `unobserved`, `leaked`, `incomplete`, `cpu_by` |
| `processes` | for each process of a one-process run: `binary_id`, `tests` (in the order they ran), `cpu_s`, `user_s`, `system_s`, `wall_s`, `exit_code` or `signal`, `kind`, `leaked`, `tree`, `layer`, `instructions` (null where uncounted); empty otherwise |
| `layers` | for each tree and layer with a process in a one-process run, or with a ledger a figure at the head or at main: `tree`, `layer`, `cpu_s`, `measured_s`, `main_s`, `ceiling_s`, `budget_s`, `main_budget_s`, `lowest_s`, `ideal_s`, `reference_s`, `over`, `main_over`, `grew`, `instructions`, `main_instructions`, `instructions_ceiling`, `instructions_budget`, `instructions_lowest`, `main_instructions_budget`, `main_instructions_lowest`, `ideal_instructions`, `instructions_growth`. A real pair's nextest run has CPU rows; other nextest runs and tools have none |
| `trees` | for each tree with a row in `layers`: `tree`, `cpu_s`, `main_s`, `ceiling_s`, `budget_s`, `ideal_s`, `instructions`, `main_instructions`; empty otherwise |
| `step` | the repository step's `cpu_s`, `instructions` and `wall_s`, summed over its processes, or null |
| `counting` | a one-process run's `{counted, why}` from its `results.json`; null otherwise |
| `references` | for each test a one-process run ran alone: `binary_id`, `test_name`, `tree`, `layer`, `why`, `wall_s`, `main_wall_s`, `cpu_s`, `main_cpu_s`, `main_from` (`base`, `ledger` or null), `reference_s`, `line_s`, `limit_s`, `over`, `alone`, `main_alone`, `swinging` |
| `swings` | for each test of the given ledger whose last three figures alone lie past half again apart: `binary_id`, `test_name`, `tree`, `layer`, `alone`; empty without a ledger |

`suite`'s `cpu_by` is `"test"` for a nextest run and tools and `"process"` for a one-process run. In a one-process run, `tests`' `cpu_s`, `user_s`, `system_s`, `leaked` and `incomplete` are null ("not measured") and `attempts` is 1; a test's `starved` is 1 for a starved or cancelled test, and each test has `alone` (`"passed"`, `"failed"` or null, its diagnostic's result) and `before` (the tests before it in its process, where it failed). A process's `kind` is `tests`, `fresh` (after a process that ended before its names did), `alone` (a failure's diagnostic), `reference` (one test alone) or `empty` (its binary selecting no test); only `tests` and `fresh` count in the suite's, layers', binaries' and ledger's sums, the repository step's apart. A process a forced kill left without its record counts in none, so the sum is a lower bound. An unobserved attempt is neither passed nor failed: under nextest a caller reading JUnit sees it as a `test abort` failure and maps it by `unobserved`; in a one-process run it has no JUnit case.

### Lines a caller reads

- **The repair line,** `cpu.py`'s `REPAIR_LINE`, ends each budget red, reference red and figure refusal:

  ```
  repair: read skein/docs/foundation/testing-strategy.md in full first, then ask 8.1's three questions in order: does the test belong to its tier; if it does, can it be made faster; if neither, take the measurements to the user.
  ```
- `test over its reference: BINARY_ID TEST_NAME: FIGURE CPU s alone, limit LIMIT s`, three decimals, in `over_budget` with `gate` and in `warnings` without; the code may continue it.
- `test not measured alone: BINARY_ID TEST_NAME: OUTCOME`, `test flagged without its figure at main: BINARY_ID TEST_NAME: FIGURE CPU s alone, reference REFERENCE s`, `test swings alone at the head: BINARY_ID TEST_NAME: A, B, C CPU s alone` and `test swings alone at main: BINARY_ID TEST_NAME: A, B, C CPU s alone`: warnings, never red, carrying no repair line. The text after each line's second colon is the code's.
- `unplaced: BINARY has no layer`, a warning for a binary `layers.toml` doesn't place.

## `one-process`

```sh
tools/tiers/one-process [--out DIR] [--budgets PATH] [--walls PATH] [--ledger PATH] [--gate] [--layers LAYERS] [--fail-fast] PROFILE [NEXTEST_ARGS...]
tools/tiers/one-process --again RUN_DIR [--out DIR] BINARY_ID NAME...
tools/tiers/one-process --alone HEAD_DIR [--out DIR] [NEXTEST_ARGS...]
```

- **A run** lists and builds with `cargo nextest list --message-format json --profile PROFILE` and the run arguments `list` takes, behind `TIERS_WRAPPER`, then runs each selected binary's tests in one process, binaries in parallel, and prints the summary as `cpu-summary` does. The run command is `cargo nextest run --profile PROFILE --no-fail-fast` and NEXTEST_ARGS, with `--workspace` unless they name a package (`-p`, `--package`).
- **`--out DIR`:** fresh. By default a new `tiers-one-process/runs/<UTC time>-<pid>` under Cargo's target directory, its path printed first.
- **`--budgets PATH`:** the limits, `tools/tiers/budgets.toml` by default where it exists, none otherwise. **`--walls PATH`:** a walls file, TOML with a `[profile.NAME]` table holding `global-timeout` alone (a duration in nextest's syntax) for each profile it limits and nothing else; the run's profile's replaces its `global-timeout`. **`--ledger PATH`:** main's ledger for PROFILE, read before anything runs. **`--gate`:** the gate's verdict; a red layer or a test over its reference exits 1. **`--fail-fast`:** after the first failure or crash, nothing more starts, the run judges no budget and exits 100.
- **Overrides:** for each test, the first override that matches and sets a key gives it, the profile's overrides before `default`'s. Two keys are honoured, `priority` (0 where none sets it) and `test-group`; an override with `platform` that sets neither is passed over. A test in the test group `process-of-its-own` runs in a process of its own, under the group's `max-threads`: the place for a test that cannot yet leave its process as it found it, its override saying why beside it.
- **`--layers LAYERS`:** a comma-separated list of names from `layers.toml`'s `layers` list and `checks`, or `all`. For `default` and `fuzzy`, without it, a run leaves out the binaries placed `real-loop` or `end-to-end`; for any other profile it runs every layer. A binary `layers.toml` doesn't place always runs.
- **Refused before anything runs, exit 2:** a profile setup script; `test-threads` in the profile, or `-j`, `--test-threads` or `NEXTEST_TEST_THREADS`; retries other than 0 (profile, override, `--retries`, `NEXTEST_RETRIES`); a `slow-timeout` with `terminate-after`; an override with `threads-required` or `run-extra-args`, or with `platform` and a key the mode honours; a profile with `inherits`; `--no-run`, `--stress-count`, `--stress-duration`, `--debugger`, `--config-file`, `--tool-config-file`, a `--profile` or `-P` other than PROFILE; an override filter outside the mode's filtersets (`all()`, `none()`, `package()`, `binary()`, `binary_id()`, `kind()`, `test()`, with `not`, `!`, `and`, `&`, `or`, `|`, `+`, `-`, parentheses, and matchers `=`, `~`, `/…/`, `#`), or the profile's `default-filter` outside them where the caller gives no filter; a test where that default filter and nextest's selection disagree; a limits table for PROFILE with `cpu_test_s`; a walls file outside its form or without PROFILE; a ledger `ledger()` refuses or of another profile; an unknown layer or an empty list.
- **Exit statuses:** 1 over a CPU budget; else 100 where a failure stands; else 0 where the run was starved or its only blemishes are starved tests; else an empty selection's status (`--no-tests=fail`, the default, 4; `warn` and `pass`, 0) or 0; 2 for an invalid invocation or run. SIGTERM and SIGHUP stop it as an interruption.
- **`--again RUN_DIR BINARY_ID NAME...`** runs the named tests of one binary of a finished run again, in one process, from `RUN_DIR/plan.json`'s executable, environment and `global-timeout`, listing and building nothing and counting nothing. It writes a run's files but `ledger.json`. Exit: 0 where every name passed, 100 where one didn't, 2 where `plan.json` is missing, the binary unknown, a name not among its selected tests or given twice, no names, DIR not fresh, or any of `--budgets`, `--walls`, `--ledger`, `--gate`, `--layers`, `--fail-fast` given.
- **`--alone HEAD_DIR`,** from a checkout of the candidate's base, reads `HEAD_DIR/results.json`'s `profile` and its `references` entries whose `why` is `flagged`, lists only those binaries' targets (one listing per package, in name order, with `--lib`, `--bin T`, `--test T`, `--example T` or `--bench T` by the binary's id, and NEXTEST_ARGS), and runs each such test alone three times. It writes `plan.json`, `run.json`, `results.json` and `command-output.txt`, each entry's `why` `base` and its `cpu_s` the highest of its three, `outcome` `missing` where the base lacks the test. Exit: 0 once its files are written, whatever the outcomes; 2 for a `HEAD_DIR` without `results.json` or `references`, a DIR not fresh, or any of `--budgets`, `--walls`, `--ledger`, `--gate`, `--layers`, `--fail-fast` beside it. The verdict with the base is then `tools/tiers/cpu-summary HEAD_DIR --budgets tools/tiers/budgets.toml --ledger LEDGER --base DIR --gate`.
- **`TIERS_PRE_PR_REPAIR_CASE`,** where a caller sets it to a JSON array `[BINARY_ID, NAME]`, puts that test's process first; a test absent from the listing refuses the run (exit 2) and leaves the file `repair-case-missing` in the run directory. It is removed from what the tests see.

### What a test process sees

- The caller's environment without any variable starting `NEXTEST`, without `TIERS_HOLD`, and without skein's two fuzzy variables (`SKEIN_TEST_FUZZY_CAMPAIGN`, `SKEIN_TEST_FUZZY_CASE`), so every sweep takes the gate's mode; then cargo's `[env]` configuration, the `CARGO_*` package variables, `CARGO_BIN_EXE_<name>` and `NEXTEST_BIN_EXE_<name>`, `OUT_DIR`, and the dynamic library path, as nextest gives them.
- `NEXTEST_PROFILE`, the profile; `TIERS_ONE_PROCESS=1`.
- `TIERS_CHECKS_FILE`: an absolute path of the process's own in the run directory. A kit appends a line `KIND COUNT` for checks it did, KIND matching `[a-z][a-z0-9-]{0,31}` and COUNT a decimal integer of at least 1. A malformed line refuses the run.
- **A starved pass:** a test that ends its process with exit 0 and no libtest result, its output's last line starting `skein-world: starved:`, is starved, a warning. A test with a result keeps libtest's word.

## `test` and `build-profile-targets`

- **`tools/tiers/test NEXTEST_ARGS...`** runs `cargo nextest run NEXTEST_ARGS...` and exits with its status. On Linux x86_64 and aarch64 with `perf_event_paranoid` at most 2, `cc` present, no runner already set for the host and no `--config` argument or Cargo configuration file holding `runner` or `include`, it counts each test's instructions through `count-runner.c` (built as `target/tiers-count-runner` in the repository); otherwise it runs nextest plainly. Where it counted and the repository holds `refs/temper/counts`, it then prints to stderr, sorted, a line `budgets: TREE PROFILE LAYER: …` for each tree and layer of the run's binaries and `budgets: BINARY is not in main's counts; …` for each binary main's counts lack. They are advisory; their text after the first colon is the code's.
- **`tools/tiers/build-profile-targets --workspace | -p PACKAGE ...`** runs `cargo nextest run --no-run` with its arguments, building every test program of that selection. Exit: 0 where the build succeeds, an empty selection's 4 included; otherwise the build's status, or 128 plus the signal that ended it.

## `campaign`

```sh
tools/tiers/campaign TREE [--rounds N] [--seed SEED] [--out DIR] [--last DIR]
```

- **TREE** is `skein`, `smith`, `jig`, `temper` or `hearth`, with a profile `campaign-TREE`. **`--rounds N`:** a positive integer, 1 by default. **`--seed SEED`:** sixteen hex digits, either case, no prefix; round r's seed is `mix(mix(SEED) ^ r)` with skein's sweep mix; without it each round's seed is drawn. **`--out DIR`:** absent or empty; by default a new `tiers-campaign/TREE/<UTC time>-<pid>` under Cargo's target directory. The directory is printed first. **`--last DIR`:** the tree's last campaign's directory; only its `campaign.json` is read, once, before anything runs.
- **A round** prints `campaign: round R of N seed SEED`, then runs `tools/tiers/run --cpu DIR/round-R TREE campaign` with `SKEIN_TEST_FUZZY_CAMPAIGN` set to its seed and `SKEIN_TEST_FUZZY_CASE` removed. **A replay** of a round's failing case K runs `tools/tiers/run --cpu DIR/round-R-replay-K TREE campaign -- -E 'binary_id(=BINARY) & test(=NAME)'` with `SKEIN_TEST_FUZZY_CASE` set to the case's seed and `SKEIN_TEST_FUZZY_CAMPAIGN` removed. A person replays a case with `SKEIN_TEST_FUZZY_CASE=SEED tools/tiers/run TREE campaign -- -E 'binary_id(=BINARY) & test(=NAME)'`.
- **It reads** each test's JUnit output for skein's sweep lines, each at a line's start: `fuzzy case: TEST seed SEED` (then `: FINDING` where the check returned one), `fuzzy cases: TEST N`, `fuzzy reach: SWEEP FAMILY/KIND N` and `fuzzy input: TEST seed SEED DIGEST`.
- **Refused before anything runs, exit 2:** an invalid invocation; `no campaign pair for TREE`; a `--out` that exists and isn't empty; tracked files that differ from the checkout's commit; `--last DIR holds no campaign: WHY` or `--last DIR is a campaign of OTHER, not TREE`.
- **Exit statuses:** 0 where every round ran and none had a failing case or a failure outside a case; 1 where one did; 2 where it was refused or ended early (a listing, a round or a replay that didn't run, or an interruption: SIGINT, SIGTERM or SIGHUP). Starvation and CPU warnings leave it as it is.
- **A finding's title** is `TEST fails on a fresh seed: FIRST LINE`, control characters made spaces, cut at 200 bytes on a character's boundary; its body is within 4,096 bytes and, with `--last`, holds `Also in the last campaign, at LAST.`, `Not in the last campaign, at LAST.` or `Not in the last campaign, at LAST (it ended early, at STEP).`

### `campaign.json`

Written whole and renamed into place after the listing, each round and each replay, beside `summary.txt` (a person's reading; its layout is the code's) and each round's and replay's run directory. One object; seeds are sixteen lower-case hex digits; directories are relative to the campaign's but `last`'s.

- `tree`, `pair`, `commit`, `seed` (the `--seed`'s in lower case, or null), `rounds_asked`;
- `last`: null without `--last`, else `directory` (absolute), `commit` and `ended` (null, or the last campaign's ended `step`);
- `selection`: each listed test's `binary` and `test`;
- `rounds`: each with `round`, `seed`, `directory`, `returncode`, `starved`; `tests`, each `binary`, `test`, `outcome` (`passed`, `failed` or `unfinished`), `time_s`, `cases` (null where it took none); `cases`, each failing case's `binary`, `test`, `identity`, `seed`, `first_line`, `command` and `replay` (`directory`, `verdict` of `failed`, `passed` or `unreplayed`, `why`, `first_line`, `input`, each null where it doesn't apply); `failures`, each `binary`, `test`, `first_line`; `reach`, each `sweep`, `kind` (`FAMILY/KIND`), `cases`; `unfinished`, each `binary`, `test`; `layers` and `warnings`, the round's summary's;
- `findings`: each `binary`, `test`, `identity`, `signature` (the first line with each run of ASCII digits read as `N`), `first_line`, `round`, `command`, `count`, `seeds` (at most 8, each `seed` and `round`), `title`, `body`, `last` (null without `--last`, else whether the last campaign held a finding of the same `binary`, `test` and `signature`);
- `nonreplaying` and `unreplayed`: cases as a round's `cases`, each with its `round`;
- `reach`, the rounds' summed, and `never_fell`, each `sweep` and `kind` at nought;
- `ended`: null, or `step` (`listing`, `round`, `replay` or `interrupted`), `round`, `replay`, `returncode` and `output`, the step's last 20 lines.

`--last` refuses a `campaign.json` that is missing, unreadable or no JSON object, has no `tree` string, no `commit` of 40 or 64 lower-case hex digits, no `findings` list, an `ended` neither null nor an object with a `step` string, or a finding without `binary`, `test` and `signature` strings.

## `figures.py`

```sh
python3 -I -B tools/tiers/figures.py --base BASE [--head HEAD] [--merged REV]...
```

Compares `tools/tiers/budgets.toml` between committed trees BASE and HEAD (`HEAD` by default), never the working tree. Exit: 0 where it passes; 1 where it refuses; 2 for a usage error, a git failure, a file that isn't TOML or a figure of the wrong type.

- `figures: tools/tiers/budgets.toml unchanged since BASE` and `figures: tools/tiers/budgets.toml alone changed since BASE: the user's figures` pass.
- Otherwise each raise is `figure raised: PLACE: BASE_FIGURE to HEAD_FIGURE`, each addition `figure added: PLACE: HEAD_FIGURE`, each figure as Python's `str` gives it or `none`, and each added budget check reason `budget check reason added: PROFILE budget check reason BINARY: REASON`, REASON the line as JSON. PLACE is one of `PROFILE GROUP LAYER ceiling`, `PROFILE ceilings' sum`, `PROFILE references LAYER`, `PROFILE GROUP LAYER reference`, `PROFILE GROUP ideal`, `PROFILE GROUP LAYER ideal`, `PROFILE GROUP LAYER instruction ceiling`, `PROFILE GROUP LAYER instruction ideal`, `PROFILE GROUP LAYER instruction accepted level`, `PROFILE move FROM to TO instructions (REASON)` (with ` #2`, ` #3` for later ranks), `PROFILE reason BINARY TEST`, `PAIR KEY` and `tools SUITE KEY`. Then `figures: N raised or added since BASE` (`since BASE and REV1[ and REV2…]` with `--merged`), and the repair line where N is above 0.
- **A batch:** where HEAD's first-parent line reaches BASE through two or more merges and no `--merged` is given, each member is judged by its own change: first `figures: HEAD stacks M members on BASE: each judged by its own change`, then each member's lines ending `figures: K raised or added since BELOW`, then the total line.
- **`--merged REV`:** a finding stands only where every REV, compared with HEAD by the same rules, names its place too; added budget check reasons stand regardless.

## `counts.py`

```sh
python3 -I -B tools/tiers/counts.py export --ledger default=PATH [--ledger fuzzy=PATH] [--head REV] --out DIR
```

Writes `counts.json` and `allowances.tsv` into DIR from main's ledgers and REV's (`HEAD` by default) last twenty first-parent commits, for the gate's runner to publish as one commit at `refs/temper/counts`. Exit: 0, printing `counts: N binaries over C commits, main SHA10, in DIR`; 2 for a ledger `ledger()` refuses, a ledger of the other profile, a profile given twice or a git failure.

- **`counts.json`:** `{"version": 1, "commits": [oldest, …, newest], "profiles": {PROFILE: {"binaries": {BINARY_ID: {"tree", "layer", "cpu_s", "counts": {SHA: COUNT}}}, "moves": [...]}}}`. At commit C a binary has the count of its newest entry at or before C, none before its first; its tree, layer and `cpu_s` are those at the newest commit, and `moves` the ledger's.
- **`allowances.tsv`:** tab-separated lines: `version 1`; `main SHA`; `binary PROFILE BINARY_ID TREE LAYER` for each binary; `layer PROFILE TREE LAYER COUNT ALLOWANCE` for each layer, ALLOWANCE `max(COUNT // 50, 1000000000)`, or the layer's accepted level in REV's `budgets.toml` less COUNT where larger.

## `results.py`

```sh
python3 -I -B tools/tiers/results.py --out FILE JUNIT...
```

Merges JUnit files (any whose cases are `testcase` elements with `classname` and `name`, at any depth) into FILE, replacing it. A case's outcome is read from its own children: `failure` or `error` is failed, else `skipped` is skipped, else passed. Exit: 0 where every input was read and FILE written; 1 where FILE was written and one or more inputs couldn't be read, each named on stderr; 2 for a usage error, or where FILE couldn't be written, which leaves none.

**FILE** is one UTF-8 JUnit document: an XML declaration, then `<testsuites name="results">` holding one `<testsuite name="results">` holding every case. A case is `<testcase classname="C" name="N"/>` passed, with a `<failure/>` child failed, with a `<skipped/>` child skipped; nothing else. Attribute values escape `&`, `<`, `>` and `"`. Each case appears once, by its id `classname.name`; listed twice it is failed over passed over skipped. Cases are in their ids' byte order. A case no input holds is absent: temper reads it as not observed. Nothing is capped. The after-landing tier's runner writes it as `results.xml`, which the tier workflow uploads as the artifact `results`.

## Run directories

A caller reads these files; a name ending `.tmp` is no record, and `plan.json`, `repository.toml` and `nextest.toml` are inputs, not results.

- **`run --cpu`** (and `cpu.py`'s `execute`): `run.json` with `profile`, `finished`, `starved`, `wall_s`, `returncode` (the command's) and `cancel_code` (always null); `command-output.txt`, the forwarded output; `junit.xml`, nextest's report, where it wrote one; `records/`, one file per attempt; `starved.json` with `wall_hard_s`, only where the wall hard limit passed. A run nextest's `global-timeout` cancelled is starved: `summary` reads `Cancelling due to global timeout` from the output.
- **An attempt's record,** and a `cpu-run` suite record: one JSON line with `profile`, `binary_id`, `test_name`, `attempt` (from 1), `user_s`, `system_s`, `wall_s`, `start_s`, `exit_code` or `signal`, `complete`, `complete_scope`, `leaked`, `pending`, `settling`, `interrupted` and `wrapper_cpu_s`; a suite record has `profile` `tools`, `test_name` `suite`, `attempt` 1 and a boolean `starved`. An initial record (`pending` true) precedes the command; `complete` is true only once settlement is proven.
- **`one-process`:** `run.json` with the keys above (`returncode` the lanes', `-9` after a forced kill), `mode` `"one-process"` and `lanes`; `command-output.txt`: the listing's output, `tiers: not counting instructions: WHY` where the run doesn't count, a status line for each test as it ends (`PASS`, `FAIL`, `CRASH`, `STARVED`, `CANCEL`, with its wall, binary id and name) and each failure's output, `BINARY_ID NAME: may depend on an earlier test: BEFORE, ...` or `BINARY_ID NAME: failed alone too` for each failure's diagnostic, and the summary; `junit.xml` in nextest's shape (a `testsuite` per binary id, a `testcase` with `name` the test, `classname` the binary id and `time` its wall for each test that ran; `failure` of type `test failure` for a failure or a crash with its exit code, `test abort` with `process aborted with signal N (NAME)` for a signal, `test abort` for a cancellation; none for a starved test; output in `system-out` but for a pass; no case for an unobserved test); `results.json`; `ledger.json`, but after a fail-fast stop or `--again`; `starved.json` as above. `--alone` writes no `junit.xml` or `ledger.json`. The run also keeps each test's wall in `TARGET/tiers-one-process/times.json` for later estimates; nothing reads it as a result.

### `results.json`

One object: `processes`, each with its binary id, `kind`, its tests in the order they ran, user and system seconds, wall, exit status or signal, `leaked`, `tree`, `layer`, `instructions` (a nonnegative integer or null) and `checks` (counts by kind); `counting`, `{"counted": BOOL, "why": WHY}` or null; `commit`, the checkout's `HEAD` (40 or 64 lower-case hex digits) or null; `layers`, the layers file's list; `selected_layers`, the layers the run ran, in the list's order, then `checks`; `workspace`, the workspace's test binaries, each placed and marked listed or not; `selected_packages`; `test_filtered`; each test's outcome (`passed`, `failed`, `crashed`, `starved`, `cancelled`), wall, process (none where a forced kill left it without a record), the tests before it and its alone result where it failed, and its output where it didn't pass; the unobserved tests; the selection's count; the cancellation; `fail_fast: true` where a failure stopped admission; and `references`.

**`references`,** one entry for each test run alone, ordered by binary id then name: `binary_id`, `test_name`; `why`, `new`, `flagged` or `base`; `runs`, in round order, each `outcome` (as a test's, or `unobserved`), `process` and `empty_process` (indexes into `processes`, or null) and `cpu_s` (or null); `cpu_s`, the lowest of the runs' figures at the head and the highest at the base, or null; `outcome`, `process` and `empty_process` of the run `cpu_s` takes (`missing` at the base where the test is gone); `run_limit_s`, the first round's limit, or null. An entry without `runs`, from an older base, reads as one run of its own fields.

### `ledger.json`

Main's ledger for one suite as it will stand should the run's candidate land: the given ledger, or an empty one, with the run's figures folded in. The gate's runner keeps the landed run's and passes it to the next gate as `--ledger`. One JSON object:

```json
{"ledger": 7, "profile": "default",
 "binaries": {"temper-engine::domain": {"tree": "temper", "layer": "domain", "cpu": [60.4, 63.0, 61.2],
                                        "tests": {"forge::opens": [0.011, 0.012, 0.010]},
                                        "alone": {"forge::opens": [0.008]},
                                        "counts": [{"commit": "1f3a...", "instructions": 482103771120}],
                                        "checks": {"store-check": 16}}},
 "budgets": {"temper": {"domain": {"ceiling_s": 141, "lowest_s": 118.4,
                                    "instructions_ceiling": 900000000000,
                                    "instructions_lowest": 482109310442}}},
 "moves": [{"from": "temper.simulated", "to": "temper.domain", "cpu_s": 12, "why": "..."}],
 "check_reasons": [], "spent_check_reasons": []}
```

- `ledger`, the form's version; `profile`, `default` or `fuzzy`;
- `binaries`, by binary id: `tree`, one of `skein`, `smith`, `jig`, `temper`, `hearth`, `repository`; `layer`, a layer's name, `checks`, or null; `cpu`, one to three CPU figures, oldest first, whose median is its figure at main; `tests`, by name, one to three walls; `alone`, by name, one to three CPU figures alone, every name in `tests`; `counts`, none to 100 entries, oldest first, each `commit` (or null) and `instructions`, the last its count at main; `checks`, totals by kind;
- `budgets`, by group and layer: `ceiling_s` and `lowest_s`, and for an instruction ceiling `instructions_ceiling` and `instructions_lowest` (null until a complete count);
- `moves`, `check_reasons`: main's budgets file's for the profile; `spent_check_reasons`, the budget check reasons a landed run has spent.

Every figure is a finite number at least 0, never a boolean; a count an integer at least 0; a commit 40 or 64 lower-case hex digits; no other key. Every run writes version 7. `ledger()` reads versions 1 to 7: versions 1 to 3 read with `counts` empty (version 2 with `cpu_s`, one figure, in place of `cpu`; version 1 without `alone` too), each binary checked against its own version's keys; versions 1 to 5 with empty `checks`; version 6 as version 7, its `coverage_reasons` and `spent_coverage_reasons` moved into `check_reasons` and `spent_check_reasons`. A reader before version 7 refuses version 7.

## `cpu.py` for callers

A caller loads `tools/tiers/cpu.py` with `runpy.run_path` and calls from the returned namespace; relative paths are the checkout root's. Each raises `ValueError` on what it refuses.

- `budgets(path, pairs=None, layers=Path('tools/tiers/layers.toml'))`: the budgets file as a dictionary, the `limits` of the functions below. Its form is the function's.
- `prepare(directory, profile, wrapper, config=Path('.config/nextest.toml'))`: makes `directory` (0700, empty) a collector for one nextest run under the wrapper binary, writes its unfinished `run.json` and returns `['--config-file', 'DIR/repository.toml', '--tool-config-file', 'tiers-cpu:DIR/nextest.toml']`, DIR absolute, for the caller to append to its nextest command.
- `execute(command, env, directory, profile, limits)`: runs the command in a session of its own, stdin closed, output forwarded, holding the profile's `wall_hard_s`; writes `run.json` and `command-output.txt`, prints the summary and returns 1 over a CPU budget, else 100 where a failure stands, else 0 where the run starved or nextest's failure came from timeout terminations alone, else the command's own status.
- `execute_one_process(command, env, directory, profile, limits, config=Path('.config/nextest.toml'), walls=None, gate=False, ledger=None, selected_layers=None, *, fail_fast=False)`: `one-process`'s run, with the same statuses.
- `ledger(path)`: a ledger, checked against its form.
- `summary(directory, limits=None, pair=None, expected=None, gate=False, ledger=None, base=None, layers=Path('tools/tiers/layers.toml'))`: the summary above. An unreadable or malformed file raises `OSError`, `KeyError`, `TypeError` or `ParseError`.
- `print_summary(result, as_json=False)`; `REPAIR_LINE`.

## Tables callers read

- **`bundles.toml`:** one table per tree with a browser pair (`skein`, `jig`, `temper`), with exactly `package` (the wasm package), `out` (a plain directory name under the target directory), `variable` (the environment variable that gives tests the bundle's absolute path), `options` (the bundle tool's options, asset paths relative to the checkout root) and `features` (Cargo features, possibly empty). A runner that builds a pair's bundle runs `cargo build --target wasm32-unknown-unknown [--features F1,F2] -p PACKAGE`, `cargo build -p skein-ui-bundle`, then `TARGET/debug/skein-ui-bundle --module TARGET/wasm32-unknown-unknown/debug/MODULE.wasm --name MODULE --prefix /bundle/ OPTIONS... --out TARGET/OUT`, MODULE the package's name with `-` made `_`, and sets VARIABLE to `TARGET/OUT`. A table or field missing, of the wrong type, or not in this list refuses the pair (exit 2).
- **`packages.toml`:** for each pair, its sorted, unique package names; `[binaries]`, for each pair, a list (possibly empty) of `{ package, bin }` records sorted and unique by package then binary, with an optional `env` (uppercase ASCII holding `_TEST_`, unique within the pair), no binary name twice; `[test-binaries]`, by package, the other packages' binaries its focused and fuzzy tests run, as records without `env`. Names are ASCII letters, digits, `_` and `-`.
- **`layers.toml`:** `layers`, the layers' names bottom first; then a table per tree mapping a binary id (as nextest names it) to its layer.
