Contract: `tools/fuzz/run`'s command line, refusals, exit and output files, and `targets.toml`'s form; whoever runs the fuzz targets and reads their report, and each world that adds a target, depend on it.

# The fuzz run's command line

What the run does and why is its map, [`README.md`](README.md).

## Arguments

```sh
tools/fuzz/run [--target PACKAGE:NAME]... [--seconds N] [--jobs N] [--corpus DIR] [--out DIR] [--seeds-only]
```

From the checkout root.

- **`--target PACKAGE:NAME`:** a target of the table, PACKAGE its package's directory as the
  table names it (`skein/tests/http:server`). Repeated, each once; without it, every target,
  in the table's order.
- **`--seconds N`:** a positive integer, each target's fuzzing time, 600 by default. It bounds
  fuzzing alone. Refused with `--seeds-only`.
- **`--jobs N`:** a positive integer, how many targets run at once, 1 by default. A target's
  steps run in order within its job; the builds come before any target.
- **`--corpus DIR`:** the corpora's root, outside the checkout, a directory or absent: each
  target's corpus is `DIR/<name>/`, made where absent, and what it already holds is kept and
  fuzzed from. By default, `corpus/` under `--out`. Refused with `--seeds-only`.
- **`--out DIR`:** absent or empty, and outside the checkout. By default a fresh
  `fabrig-fuzz-<UTC time>-<pid>` in the system's temporary directory (Python's
  `tempfile.gettempdir()`), the time as `YYYYMMDDTHHMMSSZ`.
- **`--seeds-only`:** each target's seeds replayed once and their coverage measured, its gaps
  the seeds'; no input made, no corpus written.

Options are not abbreviated.

## What it needs

- The toolchain `rust-toolchain.toml` pins, a dated `nightly-YYYY-MM-DD`, on
  `x86_64-unknown-linux-gnu`, with its `llvm-tools`: `llvm-profdata` and `llvm-cov` in its
  sysroot's `lib/rustlib/x86_64-unknown-linux-gnu/bin/`.
- cargo-fuzz **0.13.2**: `cargo fuzz --version` prints `cargo-fuzz 0.13.2`.
- Cargo's local cache: builds run offline (`CARGO_NET_OFFLINE=true`, `CARGO_INCREMENTAL=0`),
  with the caller's `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS` and `LLVM_PROFILE_FILE` removed. The
  run installs nothing.

## Refusals

Before anything runs, the run is refused, exit 2, with one line on standard error,
`fuzz: refused: WHY`, for:

- an invalid invocation: an unknown option, a count that isn't a positive integer, a `--target`
  the table doesn't hold or names twice, `--seconds` or `--corpus` with `--seeds-only`, a
  `--out` that exists and isn't an empty directory or lies inside the checkout, a `--corpus`
  inside the checkout or that exists and isn't a directory;
- a `CARGO_HOME` or `RUSTUP_HOME` inside the checkout;
- a checkout with no commit;
- a table that fails its checks (below), naming the target and the check;
- a `rust-toolchain.toml` that pins no dated nightly; a host other than
  `x86_64-unknown-linux-gnu`; `cargo fuzz` absent or of another version; `llvm-tools` absent;
- a checkout whose tracked files differ from its commit.

The run's commit is the checkout's `HEAD`, read once before anything runs.

## Bounds

A build is stopped past 1800 seconds; a fuzzing process past its seconds left and then 60
more; every other process past 60 seconds. A process stopped at its bound is the target's
error, but for a minimising, after which the finding keeps the input it had. Each fuzzing
process runs with `-max_len=` its `max_len`, `-timeout=10`, `-malloc_limit_mb=256`,
`-rss_limit_mb=2048` and the target's dictionary. SIGINT, SIGTERM or SIGHUP stops every
process running and ends the run.

## Exit codes and standard output

- `0`: nothing found.
- `1`: a target has a finding or a seed failure.
- `2`: the run was refused or ended early, or a target has an error, whatever else it found.

Once past its refusals the run prints `Out: DIR` first; at its end, `summary.txt`'s text, then
`Out: DIR; exit N`.

## `targets.toml`

One `[[target]]` table for each target, at least one, in the order a run takes them, and no
other top-level key. Each holds these keys, each of its type, and no other:

- **`package`** (string): the package's directory from the checkout root, the `--fuzz-dir` of
  its builds. Its `Cargo.toml` has `[package.metadata] cargo-fuzz = true`.
- **`name`** (string): the target's `[[bin]]` in that package, matching `[a-z][a-z0-9_-]*`,
  unique across the table; it names the target's directories under `--out` and the corpora's
  root.
- **`seeds`** (non-empty list of strings): the checked-in seeds, each a path from the package's
  directory, none named twice.
- **`dictionary`** (string): libFuzzer's dictionary, a path from the package's directory.
- **`max_len`** (positive integer): the longest input in bytes, libFuzzer's `-max_len`.
- **`lead`** (non-negative integer): how many zero bytes lead each seed.
- **`sources`** (string): a directory from the checkout root, to which the target's coverage
  and gaps are restricted.

Each seed and the dictionary must be a regular file committed at the run's commit within the
package, so that no untracked file, link or glob becomes an input; each seed, led, is at most
`max_len` bytes. Every path is relative and normal, of the characters `A-Za-z0-9._/-`, with no
`..` component, and `package` and `sources` resolve inside the checkout. The seeds are reviewed local
fixtures alone, with no real endpoint and no credential. Every `[[bin]]` of every package
marked `cargo-fuzz = true` has an entry; `test_run.py` holds the committed table to it.

## Its files

`--out` holds `fuzz.json` and `summary.txt`, each written whole and renamed into place after
the builds and as each target ends. Beside them, by target: `seeds/<name>/`, the led seeds,
each named by the SHA-1 of its bytes; `corpus/<name>/`, its corpus, where no `--corpus` is
given; `artifacts/<name>/`, its failures' inputs (`crash-`, `timeout-`, `oom-` or `leak-` and
the input's SHA-1) and minimised inputs (`minimized-from-<SHA-1>`); `logs/<name>/`, each of its
processes' output; and `coverage/<name>/`, its profiles and exports. `summary.txt` says the
same as `fuzz.json` for a person; its layout is the code's.

`fuzz.json` is one object:

- `commit`, `cargo_fuzz` (the pin), `mode` (`fuzz` or `seeds-only`), `seconds` (each target's
  fuzzing time, null with `--seeds-only`), `jobs`, and `corpus` (the corpora's root, null with
  `--seeds-only`);
- `targets`, one for each target ended, in the table's order:
  - `package` and `name`; `outcome`: `error` where it has an error, else `seed-failure` where it
    has one, else `found` where it has a finding, else `passed`;
  - `seconds` (its fuzzing's wall time, to a tenth), `executions` and `executions_per_second`
    (whole), null where it wasn't fuzzed;
  - `corpus`: `start` (as fuzzing starts, the seeds in it) and `end`, each its `files` and
    `bytes`; null where it wasn't fuzzed;
  - `cov` and `ft`: libFuzzer's last status line's, from its last fuzzing process;
  - `coverage`: `seeds` and `final`, each its `functions`, `lines` and `regions`, each `covered`
    and `total`, null where not measured;
  - `gaps`, each its `file` (from the checkout root) and `function` (demangled, no hash), in
    the order of file and line;
  - `findings`, in the order of their first failures, each its `kind`, `signature`,
    `first_line`, `count` (its failures), `input` (its smallest input's path under `--out`),
    `bytes`, `text`, `minimised`, `replay` and `log` (its first replay's output);
  - `unreplayed`, the failures that pass alone, each its `kind`, `first_line` and `input`;
  - `seed_failures`, each its `kind`, `first_line` and `seeds` (each seed path whose led bytes
    are the failing input's);
  - `error`: null, or its `step` (`seeds`, `fuzz`, `replay` or `coverage`) and `returncode`,
    null where the process passed its bound or didn't start.
- `totals`: `outcomes`, the targets ended by outcome (`passed`, `found`, `seed-failure`,
  `error`); `findings`, `unreplayed` and `seed_failures`, their counts; `executions`;
  `seconds`, the targets' fuzzing summed; `wall_seconds`, the run's; and `cpu_seconds`, the
  user and system time of every process the run waited for, each to a tenth;
- `ended`: null, or where the run ended early, its `step` (`build` or `interrupted`),
  `package` (null where none) and `returncode`, and for a build `output`, its last 20 lines.

A count libFuzzer didn't print is null.

## A finding's words

- **`kind`:** the first of these whose mark the output holds: `timeout`
  (`ERROR: libFuzzer: timeout`), `out-of-memory` (`ERROR: libFuzzer: out-of-memory`), `leak`
  (`ERROR: LeakSanitizer`), `memory` (`ERROR: AddressSanitizer`), `panic` (a line
  `thread '…' panicked at …`), else `crash`.
- **`first_line`:** for the four error marks, the marked line from `ERROR:` on, for `memory` cut
  before its first `0x` and trimmed; for a panic, the line after the panic's, or that line where
  none follows; for a crash, the first line holding `ERROR: libFuzzer:` from `ERROR:` on, or
  `exited with status N`, or `killed by signal N`.
- **`signature`:** the first line with each run of ASCII digits replaced by one `N`. Two
  failures of a target are one finding where their kind and signature are one.
- **`text`:** the input as text where it is 512 bytes or fewer, else null: each byte from space
  to `~` as itself but the backslash, which is `\\`; a tab, a line feed and a carriage return as
  `\t`, `\n` and `\r`; every other byte as `\xNN` in lower-case hexadecimal.
- **`replay`:** `cargo fuzz run --fuzz-dir PACKAGE NAME INPUT`, INPUT the smallest input's
  absolute path, to run from the checkout root at the report's commit; it writes the package's
  `artifacts/` as cargo-fuzz does.
