# Code and tests

What whoever writes, reviews or plans code or tests must know, beside
`AGENTS.md`: how fabrig's code is written, what its tests are for and
how they run, and what a change passes before it lands. `AGENTS.md`, 1,
names the code's rules, skein's foundation documents; this file is
how they apply here.

## 1. Code

- A lint exception is a scoped `#[expect(..., reason = "...")]`, never `#[allow]`. A change adds one only on an item it writes or changes, where reshaping that item isn't its work.
- Comments say what is true now: no history ("originally"), no emphasis words ("actual", "genuine").
- Code doesn't cite design documents; a module's doc comment says what it is for in its own words. Existing citations may stay until their code changes.
- Step crates follow the strict subset (`skein/docs/foundation/programming-model.md, 10`): no `std`, no `unsafe` but where a module says why, every `match` lists every variant (no `_`, no `matches!`), no indexing, no unchecked arithmetic, no `as`, no `unwrap`. Only 10.2's exceptions (lib, the codecs' helpers and generated implementations) are generic code. The workspace's lints and each tree's `clippy.toml` hold it.
- A package's `[lints]` block and its `clippy.toml` are copies of a definition (`tools/lints/design.md`): a new crate takes a profile with `tools/lints/lints.py --set`, and the gate holds it there.
- Test crates are ordinary Rust under their tree's `tests/clippy.toml`: one thread, one loop, and a seed replays.
- A change to any family's schema, stored or sent, moves no version and brings no patch: every family's version is frozen, a layout is named by its fingerprint, and a value at another layout is converted by a plan derived from the two texts (`skein/docs/design/data/codec/README.md`, 5). An added field takes a default (`= value`), a renamed part its former name (`was`), a dropped field its tombstone (`skein/docs/design/data/codec/README.md`, 3), and a change no plan derives is its owner's: a store's written job (`jig/docs/design/protocol/store/layouts.md`, 6) or a wire's written converter (`jig/docs/design/protocol/channel/layouts.md`, 6). A crate keeps its families' current texts alone, never an older one. fabrig keeps no code for a layout older than what dev.fabrig.ai runs (`temper/docs/design/draft/archive/store-floor.md`; `temper/docs/design/draft/archive/layouts-both-ways.md`, 7.4): a job, a converter or a tombstone goes once dev.fabrig.ai has passed the layout that needed it, and a format outside the registry (the component's own rows, the secrets' store) is fixed at its version, a change to one designing, in its own landing, how dev.fabrig.ai's store gets there.
- A change to a deployment's configuration (`temper.toml`, a worker's configuration, a small file a build reads at its start) keeps the previous release's form readable: a member that moves or is renamed is read from its old place too, with one warning naming the new one, until dev.fabrig.ai runs a build that reads the new form; a change no plan derives brings a written converter, tested against a fixture of the previous release's form, never a deployment's own configuration (`temper/docs/design/draft/config.md`, 8).
- **A generated file is never edited or merged by hand:** a crate's `src/generated/`, goldens, prints, the help's reference pages (`temper/crates/temper-docs/help/reference/`) and counted baselines (a tree's `scripts/old-forms.txt`) are each made by their own tool. A codec's generated file has its schema, and for a translation its maps file too, as its specification. In a merge it is made again, never merged: settle any conflict in its schema, maps or generator first, then regenerate the file once from the inputs in `tools/merge/codecs.txt`, using `skein-codegen` or the family's drift test in write mode (`temper/docs/design/protocol/tooling.md`, 4.1). Verify the result with the family's drift test with `SKEIN_CODEGEN_WRITE` unset.
- A hand-written help page (`temper/crates/temper-docs/help/`) keeps its kind's byte bound (`temper/docs/design/protocol/documentation.md`, 2.2): a change or a merge that pushes one past it condenses that page, losing no fact.
- Some files are read by tests: `.config/gate/read-by-tests.txt` names them, each line with the tests that read its files, so a survey of what reads a path starts there. A docs change there needs its tests.
- **When work is split into changes, each keeps to one tree,** except for a required field: the change that adds it also carries the other trees' lines that name it, each edited only in the field's name, type path or value.
- Public code names no path or address of a machine outside the repository, and nothing private: emails, UUIDs, session names, tokens.
- **No path is compiled in:** no crate's code names `env!` or `option_env!` of `CARGO_MANIFEST_DIR`, `CARGO_MANIFEST_PATH`, `CARGO_BIN_EXE_<name>` or `CARGO_TARGET_TMPDIR`. Build scripts are the exception: they read Cargo's variables when they run. rustc records each `env!` read among a crate's inputs, and a build cache keys every input, so a crate holding one is a different unit at every checkout's path, and so is every crate above it: where each gate job and workspace is a checkout at its own path, the gate of 12-16 compiled 137 of 985 crates the cache held, all above the web shell's path constants. A copied checkout's binaries also keep the first checkout's path, which a confined run cannot read. Content a crate ships is `include_str!` or `include_bytes!`, by a path relative to its source file. A tool finds the files it reads from the repository when it runs: from its arguments, its working directory or Cargo's `CARGO_MANIFEST_DIR` read then. When one is missing, it refuses with a plain error naming the file. A test finds its paths through `skein_scratch::paths` (`skein/docs/foundation/testing-strategy.md`, 8). The repository step refuses any other, naming its file and line (`tools/repository-step/design.md`, 3).

## 2. Tests

- **A test checks intent and outcome,** what a person or a caller sees, not how the code gets there, so a small change in the code needs no repair in its tests.
- **A test alone runs in under about a second,** and the whole suite stays fast as it grows.
- **Where a test goes:** behaviour a person sees is a story in the domain kit (`temper/tests/engine/kit`) wherever the kit can tell it; a step crate's edge cases and exhaustive branches are its step tests; a world or HTTP test only for what only it shows (a wire, routing).
- **An old test goes once another carries its intent:** the change that carries it deletes it and says, in a line, where its intent went.
- **A test must be able to fail:** now and then break the rule it checks by hand, see it go red, and restore it.
- **Run only what the change needs:** after each change, run the narrowest test that checks it in the package that holds it with `tools/tiers/test -p PKG --test BIN -E 'test(=NAME)'`, or use `--lib` for a library test. Run a new or failing test on its own. Add `--profile fuzzy` only for a fuzzy test. The tool takes nextest's arguments, counts each test where available and prints the layer's allowance in its `budgets:` lines once main's counts are fetched. A filter alone still builds every test binary of the package.
- When you add or rename a test environment variable, declare it in the tree's test table and its crate's `reference/test-env.md` as described in `skein/docs/foundation/cli.md`, 8. Add any new files to Git first because the check reads tracked paths. Run `tools/tiers/test -p fabrig-boundary --test repository -E 'test(=cli_names::every_name_is_declared)'` before delivery and before running a wider suite.
- Run `cargo clippy -p PKG --all-targets -- -D warnings` on the Rust code you changed while errors or lints last. If you changed a repository tool, run its own Python tests with `python3 -I -B`.
- Development builds and tests set `TEMPER_INTERNAL_BUNDLE=none`: without it, a build of `temper` builds the browser's bundle for wasm32 in a nested cargo (`temper/docs/design/client/web/bundle.md`, 1).
- Check the count: a run that selected nothing proves nothing (nextest exits 4).
- Read a failure's log before anything reruns; no unchanged rerun, except once after exit 137.
- A failure your change can't reach runs once alone: passing, it's a flake, reported with both logs and the machine; failing, it's a question.
- Fix a failure in the lowest tier that shows it: a skein fault seen downstream is reproduced in skein.
- **Before a change lands, only the focused and fuzzy suites run** (the user, 2026-11-06): never `tools/tiers/run`, a `<tier>-<tree>` profile or a tree's `scripts/browser.sh`. The browser, process and live tiers run on main after landing: a new story in one is written and compiled (`--no-run`), not run, and reported as compiled only; a failure they raise is repaired then, and that repair may run the test it repairs, by name, alone. No run of the product in a browser, a terminal or a box, no render check and no throwaway driver: a change is complete when it lands.
- **An assertion takes no test of its own,** since no test triggers one: pin what it guards through the outcomes around it (`skein/docs/foundation/programming-model.md`, 10.4).
- **A shared helper that runs seeds, samples commits or judges generated mutations** counts each one it checks with `skein_checks::count` (`skein/docs/design/testing/checks.md`) and lists its file in `tests/boundary/tests/check_counts.txt`; a loop inside one test doesn't count. The gate compares a binary's counts with main's (`tools/tiers/budgets.md`, 13).

## 3. Test budgets

The gate checks each layer's budget and check counts (`tools/tiers/budgets.md`). No change edits
`tools/tiers/budgets.toml`; a layer the gate refuses is a question for the user.

## 4. Before you push

- **Format:** run `cargo fmt -p PKG` for the packages that own the changed Rust files. Use `cargo fmt --all` when the workspace manifest, Rust toolchain, or rustfmt configuration changes.
- **Old forms:** from the root of each tree the change touches, `python3 -I -B scripts/old_forms.py`. A count only falls: a raised count is red, and `--write` only lowers a count for forms the change removed (`tools/old_forms/README.md`).
- **Clippy and the narrowest tests** of what changed, as section 2 says, since the pre-push check below compiles nothing.
- **The pre-push check,** `python3 -I -B tools/pre-pr/pre_pr.py` from the repository root, checks the paths changed since the merge base with `origin/main` without compiling or fetching: formatting, old-form counts, citations, outward names, journey pages, the library test harnesses and the budget tables (`tools/pre-pr/design.md`, 1).
- **What a branch passes to land,** and what main runs after each landing, is `.config/gate/README.md`: the gate runs Clippy and the focused and fuzzy suites among its checks; the slow tiers, the real loop and end to end run after landing.
