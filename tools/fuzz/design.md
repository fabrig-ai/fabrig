# Fuzz runs

Provisional, 2026-12-05. `tools/fuzz/run` builds the fuzz targets the worlds hold, seeds each corpus, replays the seeds, runs each target for a time, replays and minimises each failure, measures what the corpus reached, and writes a report for the user to route. Written from `skein/docs/design/draft/archive/fuzz-targets.md`, 6. The targets and their checks are the worlds' (`skein/docs/foundation/testing-strategy.md`, 6; `skein/docs/design/net/http/testing.md`, 8; `skein/docs/design/oauth/issuer.md`, 9).

## 1. In one page

- **One command** (section 2): `tools/fuzz/run`, from the checkout root, every target by default, refused before anything runs where its tools or its checkout aren't what it pins.
- **Its table** (section 3): `tools/fuzz/targets.toml`, each target's package, seeds, dictionary, longest input and fuzzed sources.
- **A run** (section 4): it builds, seeds each corpus, replays the seeds, fuzzes each target for its seconds, replays and minimises each failure, and measures coverage, listing each function no input entered.
- **What it reads** (section 5): libFuzzer's output and `llvm-cov export`'s.
- **Findings by signature** (section 6): the target, the kind and the failure's first line, with how to replay it; seed failures apart.
- **Its files and exit** (section 7): `fuzz.json` and `summary.txt` under `--out`, rewritten as each target ends; 0, 1 or 2.
- **Nothing in the worktree:** what it makes is under `--out`, under `--corpus`, or a build in Cargo's target directory.
- **By hand, off the gate:** no target runs in the gate, the delivery check or a campaign (`skein/docs/foundation/testing-strategy.md`, 6).

## 2. The command

`tools/fuzz/run [--target PACKAGE:NAME]... [--seconds N] [--jobs N] [--corpus DIR] [--out DIR]`, from the checkout root.

- **`--target PACKAGE:NAME`:** a target of the table, PACKAGE its package's directory as the table names it (`skein/tests/http:server`). Repeated, each once; without it, every target, in the table's order.
- **`--seconds N`:** a positive integer, each target's fuzzing time, 600 by default.
- **`--jobs N`:** a positive integer, how many targets run at once, one libFuzzer process each; 1 by default.
- **`--corpus DIR`:** the corpora a run starts from and grows, `DIR/<target>/`, made where absent, the caller's to keep between runs; a fresh `corpus/` under `--out` by default.
- **`--out DIR`:** absent or empty. By default a fresh `fuzz/<UTC time>-<pid>` beneath Cargo metadata's target directory. The directory is printed first.
- **The pin:** cargo-fuzz **0.13.2**, the release the machines' operator installed (2026-12-05): `cargo fuzz --version` prints `cargo-fuzz 0.13.2`. Another release is taken by changing this line and the command's one constant together.
- **The toolchain** is the checkout's, the dated nightly of `rust-toolchain.toml`, with its `llvm-tools`: `llvm-profdata` and `llvm-cov` in its sysroot's `lib/rustlib/HOST/bin/`.
- **Refused, exit 2, before anything runs,** each with one line saying why:
  - an invalid invocation: an unknown option, a count that isn't a positive integer, a `--target` the table doesn't hold or names twice, a `--out` that exists and isn't empty;
  - a table that fails its checks (section 3), naming the target and the check;
  - `cargo fuzz` absent, or of another version than the pin, naming both;
  - `llvm-tools` absent for the pinned toolchain, naming the tool and where it was looked for;
  - a checkout whose tracked files differ from its commit, since a finding must replay at its commit, as a campaign refuses one (`tools/tiers/campaign.md`, 2).
- **Its commit** is the checkout's `HEAD`, read once before anything runs.
- **An interruption** (SIGINT, SIGTERM or SIGHUP) stops the processes running and ends the run (section 7).
- **Nothing in the worktree.** Of cargo-fuzz's commands the run calls `cargo fuzz build` alone: `run` and `tmin` make `artifacts/<target>/` in the package, and `coverage` writes `coverage/<target>/` there. The run runs the built binaries itself, with the flags those commands give them and the environment `cargo fuzz run` gives them, each libFuzzer process in a directory of its own under `--out`, with an `-artifact_prefix` there, since libFuzzer writes a failing input to its working directory otherwise.

## 3. The table

`tools/fuzz/targets.toml` holds one `[[target]]` for each target, in the order a run takes them:

- **`package`:** the package's directory, from the checkout root (`skein/tests/http`): the `--fuzz-dir` of its builds and of its replay command.
- **`name`:** the target's `[[bin]]`, unique across the table, which names its directories under `--out` and `--corpus`.
- **`seeds`:** globs from the checkout root, the seeds' files: the transcripts for `server` and `client`, `fuzz/seeds/<target>/*` for the others (`skein/docs/design/net/http/testing.md`, 8; `skein/docs/design/oauth/issuer.md`, 9).
- **`lead`:** how many zero bytes lead each seed: 8 for the HTTP targets, whose first eight bytes seed the world's draws, and 0 for the issuer's.
- **`dictionary`:** its dictionary's file.
- **`max_len`:** the longest input libFuzzer makes of it, 65,536 for each, the draft's proposal, which the user took until runs measure it (2026-12-05).
- **`sources`:** the fuzzed crate's source directory, to which its coverage is restricted: `skein/crates/skein-http/src` for the HTTP targets, `skein/crates/skein-oauth-issuer/src` for the issuer's.

**Its checks,** before anything runs: each key present, of its type, and no other; `package` a directory whose `Cargo.toml` has `[package.metadata] cargo-fuzz = true` and a `[[bin]]` named `name`; each glob of `seeds` naming at least one file; `lead` a non-negative integer and `max_len` a positive one; `dictionary` a file and `sources` a directory. The command's tests hold the committed table to these, and to one more: every `[[bin]]` of every package with `cargo-fuzz = true` has its entry, so no target is left out of a run (section 8).

## 4. A run

After its refusals, in order:

1. **Builds** each package of the targets asked for, once: `cargo fuzz build --fuzz-dir PACKAGE`, cargo-fuzz's defaults (release, AddressSanitizer, the pinned toolchain); and its coverage build, the same build with `-Cinstrument-coverage` as `cargo fuzz coverage` makes it, in a target directory of its own beneath Cargo's, `fuzz-coverage`, so that neither build undoes the other. A build that fails ends the run before any target runs (section 7).
2. **Seeds** each target's corpus: each seed's file read whole and led by `lead` zero bytes, written under `--out` in `seeds/<target>/` and into the corpus, `CORPUS/<target>/`, each named by the SHA-1 of its bytes, libFuzzer's naming, so that a corpus kept between runs holds each once.
3. **Replays the seeds** through the target before fuzzing: its binary given the seeds' files, each run whole, with no `-max_len`, under step 4's limits. Where that fails, each seed runs alone, and each that fails alone is a **seed failure**: its seed's file, its kind and its first line (section 5). It is taken out of the corpus, so that the fuzzing can start, and reported apart from findings: the target or the code beneath it has drifted.
4. **Fuzzes** the target for its seconds: its binary over `CORPUS/<target>/`, with `-dict=` and `-max_len=` from the table, `-timeout=10`, `-malloc_limit_mb=256`, `-rss_limit_mb=2048`, `-max_total_time=` its seconds, `-print_final_stats=1`, and `-artifact_prefix=` its `artifacts/<target>/` under `--out`. libFuzzer stops at the first failure it makes, which ends the target's fuzzing early. The limits and the default 600 seconds are the draft's proposals, which the user took until the first runs give measurements (2026-12-05): the figures are the user's.
5. **Replays each failure alone:** each input libFuzzer wrote under the target's artifacts (`crash-`, `timeout-`, `oom-` or `leak-`), given alone to the same binary under the same limits. Failing again, it is a finding's input (section 6), minimised as `cargo fuzz tmin` minimises (`-minimize_crash=1 -runs=255`) within the target's seconds, into `minimised-` and its file's name beside it; a minimisation that fails or runs out keeps the input as found. Passing alone, it is a failure that doesn't replay, reported apart with its input.
6. **Measures coverage:** the coverage build's binary run over the final corpus as `cargo fuzz coverage` runs it (`-merge=1` into a scratch directory, each process's raw profile under `coverage/<target>/`), so that an input that crashes leaves the rest measured; the profiles merged with `llvm-profdata merge -sparse` and read with `llvm-cov export` (section 5). The target's **gaps** are the functions of its `sources` that no input entered.

Once the builds are done, each target takes steps 2 to 6 alone, `--jobs` of them at once, and the run's files are rewritten as each ends.

## 5. What it reads

- **libFuzzer's status lines** (`#N  NEW  cov: N ft: N corp: N/Nb ... exec/s: N ...`): the last one's `cov` and `ft`, the target's coverage and feature counts.
- **Its final stats** (`stat::number_of_executed_units: N`, `stat::average_exec_per_sec: N`), which libFuzzer prints at its end and at a failure: the target's executions and executions per second. Without them, the last status line's `#N` and `exec/s`.
- **A failure's kind,** from its output: `timeout` where it holds `ERROR: libFuzzer: timeout`, `oom` (out-of-memory) where it holds `ERROR: libFuzzer: out-of-memory`, `leak` where it holds `ERROR: LeakSanitizer`, and `crash` otherwise. Where libFuzzer wrote an input, its file's prefix names the same kind.
- **A failure's first line:** a Rust panic's message, its first line, the line after the first `thread '…' panicked at …`; else the text after `SUMMARY: ` of the first such line, libFuzzer's or a sanitizer's; else `no message`. A target's checks name the failed check on that line, and what replays it on the lines after (`skein/docs/foundation/testing-strategy.md`, 6).
- **`llvm-cov export`'s functions,** each with its `name`, its `count` and its `filenames`, restricted to the files under the target's `sources`. A function is its file, relative to the checkout root, and its name as the code writes its path, demangled from Rust's legacy and v0 forms with its hash dropped; it is entered where any of its copies (a generic's instances, a function in several codegen units) has a count past nought. The target's functions entered and in all, and its gaps, each file and name once, sorted.

## 6. Findings

- **A finding is one signature:** the target, the kind, and the failure's first line with each run of ASCII digits read as one `N`, the campaign's rule (`tools/tiers/campaign.md`, 5), as its replay alone reads them (section 4, step 5). Inputs of a run that share a signature are one finding; libFuzzer stopping at its first failure, a target makes at most one a run.
- **What it keeps:** its signature, its first line as read, its input as found and its smallest input, and how to replay it: `cargo fuzz run --fuzz-dir PACKAGE NAME INPUT`, INPUT the smallest input's absolute path.
- **Apart from findings:** the seed failures (section 4, step 3) and the failures that don't replay (step 5), each with its input.
- **Where it goes:** the run's report, for the user to route, as a campaign's findings go (`tools/tiers/campaign.md`, 5). Its fix is pinned where the tiers pin (`skein/docs/foundation/testing-strategy.md`, 6); the run files nothing and commits nothing.

## 7. Its files and exit

`--out` holds the run's files: `seeds/<target>/`, `corpus/<target>/` where the corpus is fresh, `artifacts/<target>/`, `coverage/<target>/`, each libFuzzer process's output under `logs/<target>/`, and two files of its own, each written whole and renamed into place after the builds and as each target ends, so that a run cut short keeps the targets it finished.

- **`fuzz.json`,** one object:
  - `commit`, `cargo_fuzz` (the pin), `seconds`, `jobs` and `corpus` (the corpora's directory, absolute);
  - `targets`, one for each target ended, in the table's order: `package`, `name`; `seconds` (its fuzzing's wall time, to a tenth), `executions`, `executions_per_second`, `corpus` (`files` and `bytes` at its end), `coverage` and `features` (section 5), and `stopped` (true where libFuzzer stopped at a failure before its time); `findings`, each `kind`, `signature`, `first_line`, `input`, `minimised` and `command`; `seed_failures`, each `seed`, `kind` and `first_line`; `nonreplaying`, each `input` and `kind`; `functions` (`entered` and `total`) and `gaps`, each `file` and `function`; and `error`, null, or where a step of the target's failed to run (a libFuzzer process that ended neither at its time nor with a failure's input, a coverage step that failed), its `step`, `returncode` and `output`, the last 20 lines;
  - `ended`: null, or where the run ended early, its `step` (`build` or `interrupted`), `package` (null where none), `returncode` and `output`, the last 20 lines.

  A seed's or a gap's file is named from the checkout root, any other path from `--out`; a count libFuzzer didn't print is null.
- **`summary.txt`:** the same for a person to read: the commit, the pin and the seconds; for each target its counts, its findings with their replay commands, its seed failures, its failures that don't replay, its error, and its gaps one a line; then where the run ended early. Its layout is the code's.
- **Exit:** 0 with no finding and no seed failure; 1 with either; 2 where it was refused, ended early, or a target has an error.

## 8. Testing

`python3 -I -B tools/fuzz/test_run.py` proves it offline, as `tools/tiers`' suites do, on recorded output kept under `tools/fuzz/fixtures/`, which `.config/fixture-readers.toml` names as that suite's: libFuzzer's output of a run to its time, of each kind of failure, of a seed replay and of a replay that passes alone, and `llvm-cov export`'s. Fakes stand for `cargo` (its `fuzz --version`, `fuzz build` and `metadata`), for the targets' binaries (printing recorded output and writing a recorded input), and for `llvm-profdata` and `llvm-cov`, each recording its arguments, its working directory and its environment. No fuzzer, build or toolchain runs.

- **The table:** each check failing alone; the committed table passing them, with every `[[bin]]` of each package with `cargo-fuzz = true` in it.
- **The command:** each refusal; each step's processes, their flags and working directories, in order; nothing written outside `--out` and `--corpus`, the checkout's `git status` unchanged; seeds led and named by their SHA-1, held once in a kept corpus; a failing seed named alone and taken out; a failure that replays minimised, one that doesn't reported apart; the exit statuses.
- **Reading:** each kind and first line, a panic's among them, and each signature's digits; the counts with final stats and without; gaps over both manglings, several copies of one function, and a file outside `sources` left out.
- **Its files:** rewritten as each target ends; a failed build ending the run with exit 2; an interruption keeping the targets ended.

## 9. Later

- **A schedule:** where runs happen, how long and how often, where the corpora persist between runs, and whether runs join the campaigns' builder (`tools/tiers/campaign.md`, 8).
- **Evidence for a sceptical reader:** a dated run with its commit, CPU-hours and findings, published once findings are fixed and pinned. The user's next step.
- **Filling the gaps** a run lists: by widening seeds and dictionaries, by new targets, or by agents taking each gap as work.
- **Running on past a finding,** in libFuzzer's fork mode, once runs show a target stopping early on a finding already routed.
- **More targets,** each in its world by the same pattern: `skein-oauth`'s callback, token answer and ID token; `skein-json`, against `skein-json-kit`'s reference reader; `skein-deflate` and gzip; the codec decoders behind the browser's connection; the HTTP client's compressed bodies. Then step functions fuzzed with recorded event sequences, and inputs that draw the side above's plans from the fuzzer's bytes (`skein/docs/foundation/testing-strategy.md`, 6).
