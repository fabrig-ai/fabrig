# Coverage-guided fuzz runs

Provisional, 2026-12-12. `tools/fuzz/run` builds the fuzz targets the worlds hold and fuzzes each from its seeds for its time. It replays each failure alone, minimises each one that fails again, measures what the seeds and the final corpus reach, and lists each function no input entered. Its report gives each finding's signature, its smallest input and how to replay it, so that the owner can fix it. Written from `skein/docs/design/draft/archive/fuzz-targets.md`, 6; where it departs from the draft, the draft's status says so (`skein/docs/design/draft/archive/fuzz-targets.status.md`). The targets and their checks are the worlds' (`skein/docs/foundation/testing-strategy.md`, 6; `skein/docs/design/net/http/testing.md`, 8; `skein/docs/design/oauth/issuer.md`, 9).

## 1. In one page

- **One command** (section 2): `tools/fuzz/run`, from the checkout root, every target by default, refused before anything runs where its tools or its checkout aren't what it pins. Fuzzing is its default; `--seeds-only` checks the seeds and measures them, and makes no input.
- **Its table** (section 3): `tools/fuzz/targets.toml`, each target's package, seeds, dictionary, longest input, lead and covered sources.
- **A run** (section 4): it builds, then for each target seeds its corpus, replays the seeds, fuzzes for the target's seconds, replays each failure alone, minimises each finding, measures the seeds' and the final corpus's coverage, and keeps everything it made.
- **What it reads** (section 5): libFuzzer's counts, a failure's kind and first line, and `llvm-cov export`'s totals and functions.
- **Findings** (section 6): the failures that fail again alone and share a signature, each with its count, its smallest input and its replay command; apart from them, the failures that don't replay and the seed failures.
- **Its files and exit** (section 7): `fuzz.json` and `summary.txt` under `--out`, outside the checkout, rewritten as each target ends, beside the seeds, corpora, inputs and logs the run made; 0, 1 or 2.
- **Nothing in the checkout:** what the run writes is under `--out` and the corpora's root; its builds are Cargo's, in Cargo's target directory.
- **By hand, off the gate:** no target runs in the gate, the delivery check or a campaign (`skein/docs/foundation/testing-strategy.md`, 6).

## 2. The command

`tools/fuzz/run [--target PACKAGE:NAME]... [--seconds N] [--jobs N] [--corpus DIR] [--out DIR] [--seeds-only]`, from the checkout root.

- **`--target PACKAGE:NAME`:** a target of the table, PACKAGE its package's directory as the table names it (`skein/tests/http:server`). Repeated, each once; without it, every target, in the table's order.
- **`--seconds N`:** a positive integer, each target's fuzzing time (section 4, step 5), 600 by default. It bounds fuzzing alone: every other process has a fixed bound (below). With `--seeds-only` nothing is fuzzed, and the option is refused rather than ignored.
- **`--jobs N`:** a positive integer, how many targets run at once, 1 by default. A target's steps run in order within its job; the builds come before any target.
- **`--corpus DIR`:** the corpora's root, outside the checkout, a directory or absent: each target's corpus is `DIR/<name>/`, made where absent, and what it already holds is kept and fuzzed from. It is the caller's to keep between runs. By default, `corpus/` under `--out`. Refused with `--seeds-only`, which makes no corpus.
- **`--out DIR`:** absent or empty, and outside the checkout. By default a fresh `fabrig-fuzz-<UTC time>-<pid>` in the system's temporary directory (Python's `tempfile.gettempdir()`). The directory is printed first.
- **`--seeds-only`:** the run without fuzzing: each target's seeds replayed once and their coverage measured, its gaps the seeds' (section 4, steps 1 to 4 and 8), no input made, no corpus written.
- **Bounds:** a build is stopped past 1800 seconds; a fuzzing process past its seconds and then 60 more; every other process (a version check, the seeds' replay, a failure's replay, a minimising, coverage's processes) past 60 seconds. A process stopped at its bound is the target's error, but for a minimising (section 4, step 7).
- **The pin:** cargo-fuzz **0.13.2**, the release the machines' operator installed (2026-12-05): `cargo fuzz --version` prints `cargo-fuzz 0.13.2`. Another release is taken by changing this line and the command's one constant together.
- **The toolchain** is the checkout's, the dated nightly of `rust-toolchain.toml`, on `x86_64-unknown-linux-gnu`, where AddressSanitizer's runtime comes with its standard library (`skein/docs/design/draft/archive/fuzz-targets.md`, 8), with its `llvm-tools`: `llvm-profdata` and `llvm-cov` in its sysroot's `lib/rustlib/HOST/bin/`. The command does not install dependencies; Cargo builds offline from the local cache.
- **Refused, exit 2, before anything runs,** each with one line saying why:
  - an invalid invocation: an unknown option, a count that isn't a positive integer, a `--target` the table doesn't hold or names twice, `--seconds` or `--corpus` with `--seeds-only`, a `--out` that exists and isn't empty or lies inside the checkout, a `--corpus` inside the checkout or that exists and isn't a directory;
  - a table that fails its checks (section 3), naming the target and the check;
  - a host other than `x86_64-unknown-linux-gnu`, naming it;
  - a `CARGO_HOME` or `RUSTUP_HOME` inside the checkout, since a build would write there;
  - `cargo fuzz` absent, or of another version than the pin, naming both;
  - `llvm-tools` absent for the pinned toolchain, naming the tool and where it was looked for;
  - a checkout whose tracked files differ from its commit, since a finding must replay at its commit, as a campaign refuses one (`tools/tiers/campaign.md`, 2).
- **Its commit** is the checkout's `HEAD`, read once before anything runs.
- **An interruption** (SIGINT, SIGTERM or SIGHUP) stops every process running and ends the run (section 7).
- **Nothing in the checkout.** Of cargo-fuzz's commands the run calls `cargo fuzz build` alone: `run` and `tmin` make `artifacts/<target>/` in the package, and `coverage` writes `coverage/<target>/` there. The run runs the built binaries itself, each with its working directory, its `-artifact_prefix` or `-exact_artifact_path` and its profiles under `--out`, and the core-file limit at nought. Its builds are in Cargo's target directory, which git ignores, as every build of the workspace is. A finding's replay command (section 6) is the owner's to run, and writes the package's `artifacts/` as `cargo fuzz run` does.

## 3. The table

`tools/fuzz/targets.toml` holds one `[[target]]` for each target, in the order a run takes them:

- **`package`:** the package's directory, from the checkout root (`skein/tests/http`): the `--fuzz-dir` of its builds.
- **`name`:** the target's `[[bin]]`, unique across the table, which names its directories under `--out` and the corpora's root.
- **`seeds`:** the checked-in seeds, each a file's path from the package's directory: the reviewed transcripts for `server` and `client`, `fuzz/seeds/<target>/<seed>` for the others (`skein/docs/design/net/http/testing.md`, 8; `skein/docs/design/oauth/issuer.md`, 9).
- **`dictionary`:** the world's dictionary, a file's path from the package's directory: `fuzz/http.dict` for the HTTP targets, `fuzz/oauth.dict` for the issuer's.
- **`max_len`:** the longest input, in bytes, libFuzzer's `-max_len`: 65536 for every target, the draft's proposal, which the user took until runs give measurements (2026-12-05).
- **`lead`:** how many zero bytes lead each seed: 8 for the HTTP targets, whose first eight bytes seed the world's draws, and 0 for the issuer's.
- **`sources`:** the fuzzed crate's source directory, from the checkout root, to which its coverage is restricted: `skein/crates/skein-http/src` for the HTTP targets, `skein/crates/skein-oauth-issuer/src` for the issuer's.

**Its checks,** before anything runs: each key present, of its type, and no other; `package` a directory in the checkout whose `Cargo.toml` has `[package.metadata] cargo-fuzz = true` and a `[[bin]]` named `name`; `name` unique; each seed and the dictionary a committed regular file within the package, read from the commit, so that no untracked file, link or glob becomes an input, and no seed named twice; `max_len` a positive integer; `lead` a non-negative integer; each seed, led, at most `max_len` bytes; `sources` a directory in the checkout. The command's tests hold the committed table to these, and to one more: every `[[bin]]` of every package with `cargo-fuzz = true` has its entry, so no target is left out of a run (section 8).

**The seeds** are reviewed local test fixtures alone, with no real endpoint and no credential. The HTTP selection takes the local request, response and event fixtures and leaves out the capture and the transcripts with real endpoints or redacted credential headers; the issuer's takes its world's synthetic seeds. The ordinary suites keep their fixtures unchanged.

## 4. A run

After its refusals, in order:

1. **Builds** each package of the targets asked for, once: `cargo fuzz build --fuzz-dir PACKAGE`, cargo-fuzz's defaults (release, AddressSanitizer, the pinned toolchain); and its coverage build, the same build with `-Cinstrument-coverage`, as `cargo fuzz coverage` makes it, in a target directory of its own beneath Cargo's, `fuzz-coverage`, so that neither build undoes the other. A build that fails ends the run before any target starts (section 7).

Then each target, `--jobs` at a time, in the table's order, its processes run with the environment `cargo fuzz run` gives a target:

2. **Seeds:** each seed read from the commit and led by `lead` zero bytes is written into `seeds/<name>/` under `--out`, named by the SHA-1 of its bytes, libFuzzer's naming, so that seeds of the same bytes are one input. Without `--seeds-only`, each is copied into the target's corpus, unless a file of its name there already holds it.
3. **Replays the seeds:** the target's binary given `seeds/<name>/` with `-runs=0`, which runs each input once and makes none, under step 5's limits. A seed that fails is a **seed failure** (section 6): the target takes no further step.
4. **Measures the seeds' coverage:** the coverage build's binary given `seeds/<name>/` with `-runs=0`, its raw profile under `--out`; the profile merged with `llvm-profdata merge -sparse` and read with `llvm-cov export` (section 5). A step of these that fails, or a process past its bound, is the target's error.
5. **Fuzzes,** unless `--seeds-only` is given: the target's binary given its corpus directory, with `-max_total_time=` the seconds left of its `--seconds`, `-dict=` its dictionary, its **limits** (`-max_len=` its `max_len`, `-timeout=10`, `-malloc_limit_mb=256` and `-rss_limit_mb=2048`), `-print_final_stats=1` and `-artifact_prefix=` `artifacts/<name>/` under `--out`. libFuzzer adds each input that reaches new code to the corpus directory. These limits and the default 600 seconds are the draft's proposals, which the user took until runs give measurements (2026-12-05): the figures are the user's.
   - **A failure** ends its process, its input written by libFuzzer as `crash-`, `timeout-`, `oom-` or `leak-` and the input's SHA-1 in `artifacts/<name>/`. The target's fuzzing starts again from its corpus as it stands, for the seconds left, so that its time is spent whatever it finds.
   - **A failure before libFuzzer's `INITED` line** failed on the starting corpus, an input a kept corpus brought: every start would fail the same way, so the target's fuzzing ends there, the failure replayed as any other.
   - **A process that ends otherwise than at its time** without writing an input, or that passes its bound, is the target's error.
6. **Replays each failure alone,** at the same build: the target's binary given the failure's input alone, under step 5's limits. Failing again, it is a finding's (section 6), read for its kind and first line (section 5); passing alone, it is a **failure that doesn't replay**.
7. **Minimises each finding,** as `cargo fuzz tmin` does, which writes `artifacts/` in the package: the target's binary given the finding's smallest input, with `-minimize_crash=1`, `-runs=255` (`tmin`'s default), `-exact_artifact_path=` `artifacts/<name>/minimized-from-<SHA-1>` (the SHA-1 of the input it starts from) and step 5's limits. The input it writes is replayed alone: failing with the finding's signature, it becomes the finding's smallest input. Where minimising writes none, fails or passes its bound, or its input fails otherwise or passes, the finding keeps the input it had, and isn't minimised.
8. **Measures the final corpus's coverage,** as step 4, over the corpus as fuzzing left it; then lists the gaps (section 5) of the last corpus measured, the seeds' with `--seeds-only`.
9. **Keeps everything** it made, and rewrites the run's files (section 7). Nothing under `--out` or the corpora's root is cleared.

## 5. What it reads

- **libFuzzer's status lines** (`#N  NEW    cov: N ft: N corp: N/Nb ...`): the last one's `cov` and `ft`, the target's coverage and feature counts, from its last fuzzing process.
- **Its final stats** (`stat::number_of_executed_units: N`), a fuzzing process's executions, or without them its last status line's `#N`; the target's executions are its fuzzing processes' summed.
- **A failure's kind and first line,** from the process's output: the first kind of these whose mark it holds, and its first line, taken from `ERROR:` on where the mark is an error line:

  | Kind | Mark | First line |
  |---|---|---|
  | `timeout` | `ERROR: libFuzzer: timeout` | that line |
  | `out-of-memory` | `ERROR: libFuzzer: out-of-memory` | that line |
  | `leak` | `ERROR: LeakSanitizer` | that line |
  | `memory` | `ERROR: AddressSanitizer` | that line, cut before its first `0x` and trimmed, since its addresses differ by run |
  | `panic` | a line `thread '…' panicked at …` | the panic message's first line, the line after it, or that line where none follows |
  | `crash` | otherwise | the first line holding `ERROR: libFuzzer:`, or without one `exited with status N` or `killed by signal N` |

  A panic aborts, so its output ends with libFuzzer's `deadly signal` too: the order reads it as a panic. Each kind's fixture (section 8) holds output like this, read so:

  | Kind | Its output | First line | Signature's line |
  |---|---|---|---|
  | `timeout` | `==4242== ERROR: libFuzzer: timeout after 10 seconds` | `ERROR: libFuzzer: timeout after 10 seconds` | `ERROR: libFuzzer: timeout after N seconds` |
  | `out-of-memory` | `==4242== ERROR: libFuzzer: out-of-memory (malloc(4294967296))` | `ERROR: libFuzzer: out-of-memory (malloc(4294967296))` | `ERROR: libFuzzer: out-of-memory (malloc(N))` |
  | `leak` | `==4242==ERROR: LeakSanitizer: detected memory leaks` | `ERROR: LeakSanitizer: detected memory leaks` | the same |
  | `memory` | `==4242==ERROR: AddressSanitizer: heap-buffer-overflow on address 0x602000000a1f at pc 0x55d0c4f1a2b3` | `ERROR: AddressSanitizer: heap-buffer-overflow on address` | the same |
  | `panic` | `thread '<unnamed>' panicked at skein/tests/http/src/fuzz.rs:61:13:`, then `server: the reference read 2 requests, the server 1` | `server: the reference read 2 requests, the server 1` | `server: the reference read N requests, the server N` |
  | `crash` | `==4242== ERROR: libFuzzer: deadly signal`, with no panic before it | `ERROR: libFuzzer: deadly signal` | the same |

- **`llvm-cov export`'s file summaries,** for the files under the target's `sources`: their `functions`, `lines` and `regions`, each `count` and `covered`, summed into the corpus's totals. Invalid or missing coverage is the target's error, not nought.
- **Its function records,** for the gaps: a function under `sources` none of whose records (its instantiations, the records sharing its file and its first region's start) ran is a **gap**, named by its file, from the checkout root, and its name demangled, without its hash, in the order of file and line.

## 6. Findings

- **A failure** is a fuzzing process's (section 4, step 5), each with the input it wrote; a target may make several.
- **A finding** is the failures that fail again alone (section 4, step 6) and share a **signature**: the target, the kind, and the first line of the replay's output with each run of ASCII digits read as one `N`, the campaign's rule (`tools/tiers/campaign.md`, 5). Findings keep the order of their first failures.
- **What it keeps:** its kind, its signature, its first line, read from its first failure's replay, its count (its failures), its smallest input, a path under `--out`, and that input's size in bytes; the input as text where it is 512 bytes or fewer, each byte from space to `~` as itself but the backslash, which is `\\`, a tab, a line feed and a carriage return as `\t`, `\n` and `\r`, and every other byte as `\xNN` in lower-case hexadecimal; whether it was minimised (section 4, step 7); its replay command, `cargo fuzz run --fuzz-dir PACKAGE NAME INPUT`, INPUT its smallest input's absolute path, from the checkout root at the report's commit; and the log of its first replay.
- **A failure that doesn't replay** passed alone: it is reported with its kind and first line, read from its fuzzing process's output, and its input, and is no finding. What only a fuzzing process's state brings about, such as memory grown across inputs, fails this way.
- **A seed failure** is the seeds' replay failing (section 4, step 3): the target or the code beneath it has drifted. It is reported apart from findings with its kind, its first line and its seed, each path in the checkout whose led bytes are the failing input's, and the target isn't fuzzed.
- **Where it goes:** the run's report, for the owner to route. A fix is pinned where the tiers pin, the input's bytes in a transcript or a test, never a committed crash file (`skein/docs/foundation/testing-strategy.md`, 6). The run files nothing and commits nothing.

## 7. Its files and exit

`--out` holds two files, `fuzz.json` and `summary.txt`, each written whole and renamed into place after the builds and as each target ends, so that a run cut short keeps the targets it finished. Beside them, by target, what the run made and keeps: `seeds/<name>/`, the led seeds; `corpus/<name>/`, its corpus, where no `--corpus` is given; `artifacts/<name>/`, its failures' and its findings' inputs; `logs/<name>/`, each of its processes' output; and `coverage/<name>/`, its profiles and exports.

- **`fuzz.json`,** one object:
  - `commit`, `cargo_fuzz` (the pin), `mode` (`fuzz` or `seeds-only`), `seconds` (each target's fuzzing time, null with `--seeds-only`), `jobs`, and `corpus` (the corpora's root, null with `--seeds-only`);
  - `targets`, one for each target ended, in the table's order:
    - `package` and `name`; `outcome`: `error` where it has an error, else `seed-failure` where it has one, else `found` where it has a finding, else `passed`;
    - `seconds` (its fuzzing's wall time, to a tenth), `executions` and `executions_per_second` (whole), null where it wasn't fuzzed;
    - `corpus`: `start` (as fuzzing starts, the seeds in it) and `end`, each its `files` and `bytes`, null where it wasn't fuzzed;
    - `cov` and `ft` (section 5);
    - `coverage`: `seeds` and `final`, each its `functions`, `lines` and `regions`, each `covered` and `total`, null where not measured;
    - `gaps`, each its `file` and `function`;
    - `findings`, each its `kind`, `signature`, `first_line`, `count`, `input`, `bytes`, `text` (null past 512 bytes), `minimised`, `replay` and `log` (section 6);
    - `unreplayed`, the failures that don't replay, each its `kind`, `first_line` and `input`;
    - `seed_failures`, each its `kind`, `first_line` and `seeds`;
    - `error`: null, or where a step failed to run, its `step` (`seeds`, `fuzz`, `replay` or `coverage`) and `returncode`, null where the process passed its bound.
  - `totals`: `outcomes`, the targets ended by outcome; `findings`, `unreplayed` and `seed_failures`, their counts; `executions`; `seconds`, the targets' fuzzing summed, `wall_seconds`, the run's, and `cpu_seconds`, the user and system time of every process the run waited for, its builds among them, each to a tenth;
  - `ended`: null, or where the run ended early, its `step` (`build` or `interrupted`), `package` (null where none), `returncode` and, for a build, `output`, its last 20 lines.

  A count libFuzzer didn't print is null.
- **`summary.txt`:** the same for a person to read: the commit, the pin, the mode and the seconds; for each target its outcome, its fuzzing's seconds, executions and executions per second, its corpus at start and end, `cov` and `ft`, the seeds' and the final corpus's coverage side by side, its gaps' count and then each gap, each finding with its signature, kind, count, input's size, text and replay command, the failures that don't replay and the seed failures; then the run's totals and where it ended early. Its layout is the code's.
- **Exit:** 0 where nothing was found; 1 where a target has a finding or a seed failure; 2 where the run was refused or ended early, or a target has an error, whatever else it found.

## 8. Testing

`python3 -I -B tools/fuzz/test_run.py` proves it offline, as `tools/tiers`' suites do, on recorded or synthetic output kept under `tools/fuzz/fixtures/`, which `.config/fixture-readers.toml` names as that suite's: libFuzzer's output of a fuzzing process that ends at its time, of a failure of each kind, and of the seeds' replay, and `llvm-cov export`'s with its function records. Fakes stand for `cargo` (its `fuzz --version`, `fuzz build` and `metadata`), for `rustc`, for the targets' binaries (printing recorded output, writing a file to their artifact path and adding inputs to their corpus), and for `llvm-profdata` and `llvm-cov`, each recording its arguments, its working directory and its environment. No fuzzer, build or toolchain runs, and no fixture holds a credential, names a real endpoint or a machine's path.

- **The table:** each check failing alone, `dictionary`'s and `max_len`'s among them; the committed table passing them, with every `[[bin]]` of each package with `cargo-fuzz = true` in it.
- **The command:** each refusal; each step's processes, their flags and working directories, in order; the fuzzing step's flags and dictionary; its start again after a failure, and none after a failure before `INITED`; `--jobs`; `--corpus` kept and grown, what it held left; `--seeds-only` checking and measuring the seeds alone; seeds led and named by their SHA-1; nothing written outside `--out` and the corpora's root, the checkout's `git status` unchanged; the exit statuses.
- **Failures:** each kind's first line and signature read from its fixture; two failures of one signature one finding with a count of two; a replay failing and passing; minimising's flags and paths, its input kept only where it fails with the finding's signature; a seed failure naming its seed's path, its target not fuzzed and the next target run.
- **Reading:** the counts with final stats and without; the totals summed over the files under `sources`, a file outside left out; the gaps read from the function records.
- **Its files:** rewritten as each target ends; a process past its bound an error; a failed build ending the run with exit 2; an interruption keeping the targets ended.

## 9. Later

- **A schedule:** where runs happen, how long and how often, where the corpora persist between runs, and whether runs join the campaigns' builder (`tools/tiers/campaign.md`, 8).
- **Evidence for a sceptical reader:** a dated run with its commit, CPU-hours and findings, published once findings are fixed and pinned. The user's next step.
- **Measured bounds:** the fuzzing limits, the default 600 seconds and the fixed bounds, once runs measure them, with what a long run shows: a target that fails at every start, or a corpus too large to measure within its bound.
- **Filling the gaps** a run lists: by widening seeds and dictionaries, by new targets, or by agents taking each as work.
- **More targets,** each in its world by the same pattern: `skein-oauth`'s callback, token answer and ID token; `skein-json`, against `skein-json-kit`'s reference reader; `skein-deflate` and gzip; the codec decoders behind the browser's connection; the HTTP client's compressed bodies. Then step functions fuzzed with recorded event sequences, and inputs that draw the side above's plans from the fuzzer's bytes (`skein/docs/foundation/testing-strategy.md`, 6).
