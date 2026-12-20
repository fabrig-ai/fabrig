# Code and tests

Read this if you write, review or plan code or tests. The code's rules are skein's foundation documents (`AGENTS.md`); this file is how they apply here.

## Code

- **Step crates follow the strict subset** (`skein/docs/foundation/programming-model.md`, 10): no `std`, no `unsafe` unless the module says why, every `match` names every variant (no `_`, no `matches!`), no indexing, no unchecked arithmetic, no `as`, no `unwrap`. Clippy holds most of it.
- **Test crates are ordinary Rust:** one thread, one loop, and a seed replays a run.
- **A lint exception** is a scoped `#[expect(..., reason = "...")]`, never `#[allow]`, and only on an item your change writes or changes.
- **A new crate** takes a lint profile with `tools/lints/lints.py --set` (`tools/lints/README.md`).
- **Comments say what is true now:** no history ("originally") and no emphasis words ("actual", "genuine").
- **Code doesn't cite design documents:** a module's doc comment says what it's for in its own words. Old citations can stay until their code changes.
- **Nothing private or outside the repository** in code: no machine's paths or addresses, emails, UUIDs, session names or tokens.
- **No path is compiled in:** no `env!` or `option_env!` of Cargo's path variables (`CARGO_MANIFEST_DIR` and the like) outside build scripts. Ship content with `include_str!` or `include_bytes!` by a relative path; a tool finds its files when it runs; a test finds its paths through `skein_scratch::paths`.
- **Generated files are never edited or merged by hand:** a crate's `src/generated/`, goldens, prints and counted baselines are each made by their own tool. In a merge, settle the conflict in the inputs (the schema, maps or generator), then regenerate from the inputs `tools/merge/codecs.txt` lists (`temper/docs/design/protocol/temper-dir/tooling.md`).
- **Schemas evolve, versions don't:** a family's version is frozen. An added field takes a default, a renamed part its former name (`was`), a dropped field a tombstone; any other change needs a written job or converter (`skein/docs/design/data/codec/layouts.md`). Remove that support once dev.fabrig.ai no longer runs the old layout.
- **Some files are read by tests:** `.config/gate/read-by-tests.txt` lists them with the tests that read them. Changing one, even a doc, means running those tests.

## Tests

- **Run the tests your change touches** as you work, in the packages that hold them: `cargo test -p PKG [-p PKG ...] --lib -- --test-threads=1 [FILTER ...]`. A filter selects every test whose path contains it (`tests::writer` picks a module; add `--exact` to match whole names), and with no filter each package's whole library suite runs. Choose what to run as you go: several packages and filters run in one command, and each filter applies to every package. Tests run one at a time, as the gate runs them. **Read the counts:** Cargo prints one per package and exits 0 even when a filter selected nothing.
- **Before you push, run what your change reaches:** the library tests of the packages you changed and of every package whose tests build on one, `tools/tests/build --kind unit -p PKG [-p PKG ...] && tools/tests/run --kind unit`. It builds as the gate does, runs the executables side by side, skips the tests `tools/tests/skip.txt` names, and fails when nothing ran.
- **Run Clippy** on the packages you changed: `CARGO_BUILD_WARNINGS=deny cargo clippy -p PKG --all-targets`, and for a package listed in `.config/gate/wasm32.txt` also `CARGO_BUILD_WARNINGS=deny cargo clippy --target wasm32-unknown-unknown -p PKG`.
- **Keep Cargo's defaults:** builds share a cache with each other and with the gate, keyed by each compile's arguments. An extra `RUSTFLAGS`, `RUSTC_WRAPPER`, `--config`, `CARGO_PROFILE_*`, `CARGO_INCREMENTAL=1`, `--release` or a short message format changes the key: the gate reuses nothing you built, and the next default build compiles again. Shorten a log after Cargo has run.
- **Only library tests run before landing.** Integration tests (`--test BIN`, the worlds under `tests/`) run on main afterwards. Run the ones you write or change: `cargo test -p PKG --test BIN -- --test-threads=1 [FILTER ...]`; one that needs a browser or a live service you don't have, compile with `--no-run`. Don't run the product in a browser, a terminal or a box to check your change.
- **On a failure,** read its output before rerunning anything; rerun unchanged only once after exit 137. A failure your change can't reach runs once alone (`cargo test -p PKG --lib -- --exact --test-threads=1 NAME`): if it passes it's a flake, so report it; if it fails, ask. Never add a test to `tools/tests/skip.txt`. Fix a failure in the lowest tree that shows it: a skein fault seen downstream is reproduced in skein.
- **An assertion gets no test of its own:** test the outcomes around it.
- **A test environment variable** is declared as `skein/docs/foundation/cli.md` says. Add new files to git first: the check, `cli_names::every_name_is_declared` in `fabrig-boundary`, reads tracked paths.
- **A shared helper that checks many cases** (seeds, sampled commits, mutations) counts each with `skein_checks::count` and lists its file in `tests/boundary/tests/check_counts.txt`.
- **Test budgets:** the gate checks each layer's budget. Don't edit `tools/tiers/budgets.toml`; if the gate refuses a layer, ask.

## Before you push

- **Format** the packages you changed: `cargo fmt -p PKG`.
- **Old forms:** in each tree you touched, run `python3 -I -B scripts/old_forms.py`. A count may only fall (`tools/old_forms/README.md`).
- **The pre-push check:** `python3 -I -B tools/pre-pr/pre_pr.py` from the repository root.
- **What the gate runs** before and after landing is in `.config/gate/README.md`.
