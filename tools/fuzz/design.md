# Fixed-corpus fuzz coverage

Provisional, 2026-12-05. `tools/fuzz/run` builds the fuzz targets the worlds hold, checks each target over its checked-in seeds within a bound, measures what those seeds reach, and writes a report of totals and outcomes, a failure flagged for its owner's review by its target and its class alone. Written from `skein/docs/design/draft/archive/fuzz-targets.md`, 6, as the run goal's request narrowed it (2026-12-05): a run makes no input of its own, and replays, minimises and keeps none (`skein/docs/design/draft/archive/fuzz-targets.status.md`). The targets and their checks are the worlds' (`skein/docs/foundation/testing-strategy.md`, 6; `skein/docs/design/net/http/testing.md`, 8; `skein/docs/design/oauth/issuer.md`, 9).

## 1. In one page

- **One command** (section 2): `tools/fuzz/run`, from the checkout root, every target by default, refused before anything runs where its tools or its checkout aren't what it pins.
- **Its table** (section 3): `tools/fuzz/targets.toml`, each target's package, seeds and covered sources.
- **A run** (section 4): it builds, then for each target writes its corpus from the checked-in seeds, checks the target over that corpus once, with no input of its own, within its seconds, and measures the corpus's coverage.
- **What it reads** (section 5): libFuzzer's counts and a failure's class, and `llvm-cov export`'s totals.
- **A failure is flagged** (section 6): its target's check stops, and the report names the target and the failure's class for its owner's review, nothing of the input or of how to bring it about.
- **Its files and exit** (section 7): `fuzz.json` and `summary.txt` under `--out`, outside the checkout, rewritten as each target ends; 0, 1 or 2.
- **Nothing in the checkout:** what the run writes is under `--out`; its builds are Cargo's, in Cargo's target directory.
- **By hand, off the gate:** no target runs in the gate, the delivery check or a campaign (`skein/docs/foundation/testing-strategy.md`, 6).

## 2. The command

`tools/fuzz/run [--target PACKAGE:NAME]... [--seconds N] [--out DIR]`, from the checkout root.

- **`--target PACKAGE:NAME`:** a target of the table, PACKAGE its package's directory as the table names it (`skein/tests/http:server`). Repeated, each once; without it, every target, in the table's order.
- **`--seconds N`:** a positive integer, the bound on each of a target's two processes (section 4, steps 3 and 4), 60 by default.
- **`--out DIR`:** absent or empty, and outside the checkout. By default a fresh `fabrig-fuzz-<UTC time>-<pid>` in the system's temporary directory (Python's `tempfile.gettempdir()`). The directory is printed first.
- **The pin:** cargo-fuzz **0.13.2**, the release the machines' operator installed (2026-12-05): `cargo fuzz --version` prints `cargo-fuzz 0.13.2`. Another release is taken by changing this line and the command's one constant together.
- **The toolchain** is the checkout's, the dated nightly of `rust-toolchain.toml`, with its `llvm-tools`: `llvm-profdata` and `llvm-cov` in its sysroot's `lib/rustlib/HOST/bin/`. The command does not install dependencies; Cargo builds offline from the local cache.
- **Refused, exit 2, before anything runs,** each with one line saying why:
  - an invalid invocation: an unknown option, a count that isn't a positive integer, a `--target` the table doesn't hold or names twice, a `--out` that exists and isn't empty, or that lies inside the checkout;
  - a table that fails its checks (section 3), naming the target and the check;
  - `cargo fuzz` absent, or of another version than the pin, naming both;
  - `llvm-tools` absent for the pinned toolchain, naming the tool and where it was looked for;
  - a checkout whose tracked files differ from its commit, since the report's figures are its commit's, as a campaign refuses one (`tools/tiers/campaign.md`, 2).
- **Its commit** is the checkout's `HEAD`, read once before anything runs.
- **An interruption** (SIGINT, SIGTERM or SIGHUP) stops the process running and ends the run (section 7).
- **Nothing in the checkout.** Of cargo-fuzz's commands the run calls `cargo fuzz build` alone: `run` and `tmin` make `artifacts/<target>/` in the package, and `coverage` writes `coverage/<target>/` there. The run runs the built binaries itself, each in a work directory of its own under `--out`, with an `-artifact_prefix` there. The run does not save failure artifacts or core dumps. Its builds are in Cargo's target directory, which git ignores, as every build of the workspace is.

## 3. The table

`tools/fuzz/targets.toml` holds one `[[target]]` for each target, in the order a run takes them:

- **`package`:** the package's directory, from the checkout root (`skein/tests/http`): the `--fuzz-dir` of its builds.
- **`name`:** the target's `[[bin]]`, unique across the table, which names its directories under `--out`.
- **`seeds`:** globs from the checkout root, the checked-in seeds' files: the transcripts for `server` and `client`, `fuzz/seeds/<target>/*` for the others (`skein/docs/design/net/http/testing.md`, 8; `skein/docs/design/oauth/issuer.md`, 9).
- **`lead`:** how many zero bytes lead each seed: 8 for the HTTP targets, whose first eight bytes seed the world's draws, and 0 for the issuer's.
- **`sources`:** the fuzzed crate's source directory, to which its coverage is restricted: `skein/crates/skein-http/src` for the HTTP targets, `skein/crates/skein-oauth-issuer/src` for the issuer's.

**Its checks,** before anything runs: each key present, of its type, and no other; `package` a directory whose `Cargo.toml` has `[package.metadata] cargo-fuzz = true` and a `[[bin]]` named `name`; each glob of `seeds` naming at least one file; `lead` a non-negative integer; `sources` a directory. The command's tests hold the committed table to these, and to one more: every `[[bin]]` of every package with `cargo-fuzz = true` has its entry, so no target is left out of a run (section 8).

Seeds must resolve to reviewed, committed regular files. Use only local test fixtures with no real endpoints or credentials. The HTTP selection uses local request, response and event fixtures and omits the capture and transcripts with real endpoints or redacted credential headers. The OAuth selection uses the issuer world's existing synthetic seeds. The ordinary suites keep their fixtures unchanged.

## 4. A run

After its refusals, in order:

1. **Builds** each package of the targets asked for, once: `cargo fuzz build --fuzz-dir PACKAGE`, cargo-fuzz's defaults (release, AddressSanitizer, the pinned toolchain); and its coverage build, the same build with `-Cinstrument-coverage` as `cargo fuzz coverage` makes it, in a target directory of its own beneath Cargo's, `fuzz-coverage`, so that neither build undoes the other. A build that fails ends the run before any target is checked (section 7).

Then each target, one at a time, in its work directory `work/<target>/` under `--out`:

2. **Writes its corpus:** each seed's file read whole and led by `lead` zero bytes, written into `work/<target>/corpus/`, named by the SHA-1 of its bytes, libFuzzer's naming, so that seeds of the same bytes are one input.
3. **Checks the target** over that corpus once: its binary given the corpus with `-runs=0`, which runs each input and makes none, under `-timeout=10`, `-malloc_limit_mb=256`, `-rss_limit_mb=2048`, `-print_final_stats=1` and `-artifact_prefix=` the work directory's `artifacts/`, with the environment `cargo fuzz run` gives it. Its output is read as it ends (section 5) and kept nowhere. A process past `--seconds` is stopped, and the target has an error. A process that fails is a **failure** (section 6): the target's check stops there, and step 4 doesn't run for it. The limits are the draft's proposals, which the user took until runs give measurements (2026-12-05): the figures are the user's.
4. **Measures coverage:** the coverage build's binary given the same corpus with `-runs=0`, each raw profile in the work directory; the profiles merged with `llvm-profdata merge -sparse` and read with `llvm-cov export` (section 5). A step of these that fails, or a process past `--seconds`, is the target's error.
5. **Clears its work directory,** whatever the target's outcome, and rewrites the run's files (section 7).

## 5. What it reads

- **libFuzzer's status lines** (`#N  INITED cov: N ft: N corp: N/Nb ...`): the last one's `cov` and `ft`, the target's coverage and feature counts.
- **Its final stats** (`stat::number_of_executed_units: N`), the target's executions; without them, the last status line's `#N`.
- **A failure's class,** from its output, the first of these that holds: `timeout` (`ERROR: libFuzzer: timeout`), `out-of-memory` (`ERROR: libFuzzer: out-of-memory`), `leak` (`ERROR: LeakSanitizer`), `memory` (`ERROR: AddressSanitizer`), `panic` (a line `thread '…' panicked at …`), and `crash` otherwise. The class is all the run takes from a failure's output.
- **`llvm-cov export`'s file summaries,** for the files under the target's `sources`: their `functions`, `lines` and `regions`, each `count` and `covered`, summed into the target's totals without reporting file or function names. Invalid or missing coverage is a tool error, not zero coverage.

## 6. A failure, flagged

- **What it is:** a target's check that failed (section 4, step 3), whatever its class: a check of the target's world, a panic, a sanitizer's report, a limit passed. Each is a possible fault the owner reviews by hand, a security fault among them.
- **What the run does:** it stops that target's check, takes no further step for it, and goes on to the next target. It replays nothing, minimises nothing, and makes no input to find what failed.
- **What the report holds:** the target and its class, flagged for the owner's review. It holds nothing of the input, of the process's output, or of how to bring the failure about; the work directory holding them is cleared (section 4, step 5).
- **Where it goes:** the run's report, for its owner to review by hand. The run files nothing and commits nothing; a fix the review finds is pinned where the tiers pin (`skein/docs/foundation/testing-strategy.md`, 6).

## 7. Its files and exit

`--out` holds two files and, while a target runs, its work directory. Each file is written whole and renamed into place after the builds and as each target ends, so that a run cut short keeps the targets it finished.

- **`fuzz.json`,** one object:
  - `commit`, `cargo_fuzz` (the pin) and `seconds`;
  - `targets`, one for each target ended, in the table's order: `package`, `name`; `outcome`, `passed`, `flagged` or `error`; `class`, a failure's (section 5) where flagged, else null; `seeds` (the corpus's `files` and `bytes`); `seconds` (its check's wall time, to a tenth), `executions`, `coverage` and `features` (section 5); `functions`, `lines` and `regions`, each `covered` and `total`, null where coverage wasn't measured; and `error`, null, or where a step failed to run, its `step` (`check`, `coverage`) and `returncode`, null where the process passed its seconds;
  - `ended`: null, or where the run ended early, its `step` (`build` or `interrupted`), `package` (null where none), `returncode` and, for a build, `output`, up to the last 20 lines of non-sensitive build diagnostics. Reports never include input details or reproduction instructions.

  A count libFuzzer didn't print is null.
- **`summary.txt`:** the same for a person to read: the commit, the pin and the seconds; for each target its outcome, counts and totals, a flagged target as `flagged for the owner's review: CLASS`; then the run's totals and where it ended early. Its layout is the code's.
- **Exit:** 0 where every target passed; 1 where a target is flagged; 2 where it was refused, ended early, or a target has an error.

## 8. Testing

`python3 -I -B tools/fuzz/test_run.py` proves it offline, as `tools/tiers`' suites do, on recorded or synthetic output kept under `tools/fuzz/fixtures/`, which `.config/fixture-readers.toml` names as that suite's: libFuzzer's output of a check that passes, of a failure of each class, and `llvm-cov export`'s. Fakes stand for `cargo` (its `fuzz --version`, `fuzz build` and `metadata`), for the targets' binaries (printing recorded output and writing a file to their artifact prefix), and for `llvm-profdata` and `llvm-cov`, each recording its arguments, its working directory and its environment. No fuzzer, build or toolchain runs, and no fixture holds a credential or names a real endpoint.

- **The table:** each check failing alone; the committed table passing them, with every `[[bin]]` of each package with `cargo-fuzz = true` in it.
- **The command:** each refusal; each step's processes, their flags and working directories, in order; nothing written outside `--out`, the checkout's `git status` unchanged; seeds led and named by their SHA-1; the exit statuses.
- **A failure:** each class read; the target's check stopped, its coverage not measured, the next target run; its report naming the target and the class, and neither the report nor anything left under `--out` holding what the fake binary printed or wrote.
- **Reading:** the counts with final stats and without; the totals summed over the files under `sources`, a file outside left out.
- **Its files:** rewritten as each target ends; a process past its seconds an error; a failed build ending the run with exit 2; an interruption keeping the targets ended.

## 9. Later

- **Fuzzing past the seeds,** with the dictionaries the worlds keep and the draft's longest input, and what follows a failure it makes, once the owner's review of what a run flags settles how such failures are handled.
- **A schedule:** where runs happen, how long and how often, and whether runs join the campaigns' builder (`tools/tiers/campaign.md`, 8).
- **Evidence for a sceptical reader:** a dated run with its commit, CPU-hours and outcomes. The user's next step.
- **Filling the gaps** coverage shows: by widening seeds, by new targets, or by agents taking each as work.
- **More targets,** each in its world by the same pattern: `skein-oauth`'s callback, token answer and ID token; `skein-json`, against `skein-json-kit`'s reference reader; `skein-deflate` and gzip; the codec decoders behind the browser's connection; the HTTP client's compressed bodies. Then step functions fuzzed with recorded event sequences, and inputs that draw the side above's plans from the fuzzer's bytes (`skein/docs/foundation/testing-strategy.md`, 6).
