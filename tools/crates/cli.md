Contract: `crates.py`'s command line, exits and output directory; whoever runs the builders runs it, and a later `figure` reads what an earlier `build` wrote.

# The crate figure's command line

What the figure measures and why is its map, [`README.md`](README.md).

## Arguments

```sh
python3 -I -B tools/crates/crates.py build --out DIR
python3 -I -B tools/crates/crates.py figure DIR
```

Run from the repository's root, with Python's standard library and git.

- **`build --out DIR`** times two builds from scratch at the checkout's `HEAD` and writes them to
  `DIR`. It refuses a working tree with changes or untracked files, and a `DIR` that exists and
  isn't an empty directory.
- **`figure DIR`** reads what `build` wrote, and the repository's history up to the build's
  commit, then prints the figure on standard output as Markdown.

## Exit codes

- `0`: done.
- `1`: a failure: a refusal, a cargo or git failure, or an input that is missing or malformed,
  with one line `crates: REASON` on standard error.
- `2`: a usage error, from the argument parser.

## The builds

- **The two shapes,** each with a fresh target directory of its own under `DIR`:
  - `libraries`: `cargo build --workspace --lib --locked --timings`;
  - `tests`: `cargo build --workspace --all-targets --locked --timings`.
- **Their environment** is the caller's, toolchain included, less `RUSTC_WRAPPER`,
  `CARGO_BUILD_RUSTC_WRAPPER` and `RUSTC_WORKSPACE_WRAPPER`, and with `CARGO_INCREMENTAL=0` and
  `TEMPER_INTERNAL_BUNDLE=none`.
- **What `DIR` keeps:**
  - `libraries.html` and `tests.html`, Cargo's timing report of each build;
  - `metadata.json`, `cargo metadata --format-version 1 --locked`, with the resolved graph;
  - `build.json`: `commit`; `branch`, `HEAD`'s branch name, absent when detached; `toolchain`,
    `rustc -vV`'s `first_line` and its `release:` line; `cpu_count`; `environment`, the variables
    set; `removed_environment`, the variables removed; and `builds`, for each shape its `start`
    (UTC, ISO 8601), its `command` and its `environment`, `CARGO_TARGET_DIR` among them.
- The target directories go once their reports are copied.

## The figure

Markdown on standard output, times in whole seconds (`N s`) and shares in whole percent:

1. `# Build`: the commit and its branch (`detached` when it has none), the toolchain, the CPU
   count, and the window's first and last landing with how many there are, or `no landings`.
2. For each shape, `## Libraries` then `## Tests`:
   - `### From scratch`: the units, their total compile and the build's wall time; the full chain
     and the pipelined chain, each as its total and its units in order with each one's time;
   - `### Landings`: how many rebuilt anything; the recompile's mean and tenth slowest; the
     chain's mean, median and tenth slowest;
   - `### Costliest members`: a table of the ten members with the largest share of the week's
     compile, `| Crate | Time | Changed | Rebuilt | Share | Above it |`.
3. `## Each landing`: a table, oldest first, of each landing's short commit, date and subject, then
   its recompile and chain in each shape.

**The window** is the build commit's first-parent commits whose committer time is within seven
days before the build commit's, itself included, less a commit with no parent. **The tenth
slowest** of n values is the ⌈n/10⌉-th from the top. A recompile's mean and tenth slowest are over
every landing; a chain's mean, median and tenth slowest are over the landings that rebuilt anything.
