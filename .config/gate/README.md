# What a branch passes to land

fabrig asks these checks of a branch before it lands on main (the gate), and of
main after each landing (the after-landing tier). A red is a red whoever runs the
check. Commands start at the checkout root; a caller may wrap each in its own
build command.

Which of fabrig's workflows temper runs as these, and how it reads their
reports, is `.temper/ci.toml` (`temper/docs/design/protocol/ci-file.md`): the
gate `gate`, `.forgejo/workflows/gate.yml`, and the tier `after`,
`.forgejo/workflows/tier-main.yml`. A change of that file lands only on an
owner's approval (`temper/docs/design/domain/forge/temper-dir.md`, 5).

## The gate

A landing check checks the branch merged onto main: every check below, with
nothing slower than the fuzzy suite (`skein/docs/design/testing/layout.md`, 1;
`skein/docs/foundation/testing-strategy.md`, 8).

The dispatched Gate reads its selector, reporter and replay tests from the
landing base. An edit confined to Gate labels, YAML comments or the reporter
runs workflow syntax and reporting checks. A routing edit replays the selector
with a stand-in for the runner's Gate, checking the calls and exit status.
The replay runs the landed tests against the proposed scripts and also runs
any changed tests. Executable workflow changes and changes that mix Gate code
with product or build inputs also run the regular Gate. A failed replay is red.

The Gate step sets `CARGO_INCREMENTAL=0` to match the after-landing builds.
The two jobs can then reuse compatible compiler outputs through the builder's cache.

The summary reads the gate's closing list when there is one and lists each
distinct diagnostic once. When the gate counted, the summary puts every gap
in one "not listed" number. The wasm32 rerun command reads package names
from the gate's list, skipping blank lines and stripping comments.

The summary drops lines from the end of the list at 40 diagnostics or the
5,000-byte summary bound. Without a count, it reports those drops separately
and notes when the JUnit text may omit earlier diagnostics. For Clippy it gives
an `all of them` command to rerun with `--keep-going`.

1. **Format:** `cargo fmt --all --check`. Rule: the root `rustfmt.toml`.
2. **Clippy, warnings denied:** `cargo clippy --workspace --all-targets -- -D warnings`.
   For a selection, replace `--workspace` with a `-p` for each package the change
   reaches. Rules: `skein/clippy.toml`,
   `smith/clippy.toml`, `jig/clippy.toml`, `temper/clippy.toml`, `hearth/clippy.toml`,
   `tests/clippy.toml` and `CODING.md`, 1 (a lint exception is a scoped `#[expect]`).
3. **The wasm32 clippy:** `cargo clippy --target wasm32-unknown-unknown -p PKG ... -- -D warnings`,
   with a `-p` for each package in `.config/gate/wasm32.txt`.
   Rule: `skein/docs/design/testing/README.md`, 10, “Checked in the gate”.
4. **The focused and fuzzy suites:** `tools/tiers/one-process --gate --walls
   .config/gate/walls.toml --ledger LEDGER default` (focused) and `tools/tiers/one-process
   --gate --walls .config/gate/walls.toml --ledger LEDGER fuzzy`, the profiles `.config/nextest.toml`
   defines: each test binary's selected tests in one process, one at a time, and
   binaries in parallel (`tools/tiers/README.md`), with nextest as their front
   end, selecting and building. One-process runs by default the layers that
   replay, step tests and domain, system, machine, protocol, io and simulated
   worlds, with the repository's checks, by `tools/tiers/layers.toml`, and the
   repository step, `fabrig-boundary::repository`, charged to no layer
   (`tools/repository-step/README.md`), and leaves
   out the real-loop and end-to-end binaries, which run after landing; it judges
   only the layers it ran, with or without `--gate` (`tools/tiers/README.md`).
   A rerun of named tests, `-E 'binary_id(=B) &
   test(=T)'`, selects within those layers too. For a selection, add a `-p` for each package, as
   in item 2, and `-p fabrig-boundary` whatever the change reaches, so that the
   repository step runs on every gate (`tools/repository-step/README.md`);
   with none, each runs the whole workspace. The walls file holds
   the gate's wall limits, 270 s focused and 215 s fuzzy, in place of the
   profiles' own (`tools/tiers/cli.md`, `one-process`), until the user sets the
   figures of the runs without the real loop and end to end
   (`temper/docs/design/draft/test-budgets.md`, 7). `--gate` asks for the
   gate's verdict on each tree's layers against `tools/tiers/budgets.toml`
   (`tools/tiers/README.md`). `LEDGER` is main's ledger for that suite,
   where the gate's runner keeps one; omit `--ledger LEDGER` until it does.
   The run writes `ledger.json` with its figures folded in, which the runner
   keeps for the next gate when the candidate lands (`tools/tiers/cli.md`).
   With a ledger, the run also runs each new and flagged test alone after the
   suite and holds it to its reference. Where its `results.json` has a
   flagged test, the runner runs `tools/tiers/one-process --alone RUN_DIR`
   from a checkout of the candidate's base, then `tools/tiers/cpu-summary
   RUN_DIR --ledger LEDGER --base BASE_RUN_DIR --gate`, whose exit status is
   the verdict with the base's figures (`tools/tiers/cli.md`).
   Rules:
   `skein/docs/foundation/testing-strategy.md`, 8 and 8.1: a CPU budget for
   each layer of each tree the gate runs, and the repository's checks', over budget is
   red, starved is a warning; a run its wall stopped
   runs once more, and stopped again it is red unless the gate's own cgroup
   was starved. Slow-tier profiles never run in the gate.
5. **The old-forms counts:** `(cd TREE && python3 -I -B scripts/old_forms.py)` for
   each tree the branch touches; add `--write` to lower counts for what it removed.
   Counts only fall (`tools/old_forms/README.md`).
6. **Citations:** `python3 -I -B tools/citations/citations.py --all`, at 0 broken.
   It reads the design's lasting documents alone: each contract, each
   `unbuilt.md` (its links only), skein's foundation and the maps of the trees
   `tools/citations/converted.txt` lists, which it also holds to their budgets.
   Rules: `DESIGN.md`, 2; `tools/citations/README.md`.
7. **The outward check:** `tools/tiers/one-process default -p fabrig-boundary`,
   part of item 4's focused suite. Rule: `tests/boundary/tests/repository/outward.rs`'s module doc and `AGENTS.md`, 1.
   The rule is absolute: any match fails, and the check has no inventory.
8. **Lint profiles and the count of catches:** `python3 -I -B tools/lints/lints.py` and
   `python3 -I -B tools/lints/panics.py`, each at 0 findings, and their tests,
   `python3 -I -B tools/lints/test_lints.py` and `python3 -I -B tools/lints/test_panics.py`.
   Rules: `tools/lints/README.md` and `tools/lints/cli.md`.
9. **The fail-stop check:** `tools/tiers/one-process default -p fabrig-boundary`,
   part of item 4's focused suite. Rule: `skein/docs/foundation/programming-model.md`, 2, and
   `tests/boundary/tests/repository/fail_stop.rs`'s module doc: every binary's `main` installs
   `skein_fail_stop`'s hook first.
10. **The command line's checks:** `tools/tiers/one-process default -p fabrig-boundary`,
    part of item 4's focused suite. Rule: `skein/docs/foundation/cli.md`, 9, and
    `tests/boundary/tests/repository/cli.rs` and `tests/boundary/tests/repository/cli_names.rs`'s
    module docs: the layout, `main.rs`'s size, no features, and declared
    environment names (check 5), with their exceptions.
12. **The size check:** `tools/tiers/one-process default -p fabrig-boundary`,
    part of item 4's focused suite. Rule: `tools/crates/README.md` and
    `tests/boundary/tests/sizes.rs`'s module doc: library and shared-family lines,
    with their shrinking exceptions.
13. **The client layouts' check:** `tools/tiers/one-process default -p fabrig-boundary`,
    part of item 4's focused suite. Rule: `jig/docs/design/protocol/client/versions.md`, 1,
    and `tests/boundary/tests/repository/client_layouts.rs`: `client_versions_are_frozen`
    compares each listed family's schema version with the landing base and refuses
    a changed version. Without a landing base, it uses the branch's merge base with
    `origin/main`, or `HEAD` when that reference is absent.
14. **The features check:** `tools/tiers/one-process default -p fabrig-boundary`,
    part of item 4's focused suite. Rule: `tools/crates/README.md` and
    `tests/boundary/tests/repository/features.rs`'s module doc: external entries carry every
    context's feature union, platform entries stay on their platforms, and
    `.cargo/config.toml` enables Cargo's workspace feature unification.
15. **The generated-tests check:** `tools/tiers/one-process default -p fabrig-boundary`,
    part of item 4's focused suite. Rule: `tools/crates/README.md` and
    `tests/boundary/tests/generated_tests.rs`'s module doc: generated records hold
    no test code, and their libraries build no test target, with shrinking
    exceptions.
16. **The layers check:** `tools/tiers/one-process default -p fabrig-boundary`,
    part of item 4's focused suite. Rule: `tools/tiers/README.md` and
    `tests/boundary/tests/repository/layers.rs`: every test binary of a tree has its layer
    in `tools/tiers/layers.toml`, by rule or by its line, and every line names a
    test binary of its tree, placed by no rule, at a layer the file names.
17. **The figures:** `python3 -I -B tools/tiers/figures.py --base BASE`, on
    the candidate, BASE the commit of main it merges onto, as item 6 runs
    on the candidate. Exit 1 refuses a change that raises a figure of
    `tools/tiers/budgets.toml` or adds a reason's line, one line naming
    each, the output ending with the repair line; a change of that file
    alone passes, whatever it does there, and so does a batched member
    whose own merge onto the one below changes it alone. The runner makes a red case of
    each `figure raised:` and `figure added:` line. Rule:
    `tools/tiers/cli.md`, `figures.py`; every figure there is the user's
    (`skein/docs/foundation/testing-strategy.md`, 8.1).
18. **The merge job's tests:** `python3 -I -B tools/merge/test_merge.py`,
    its one test with the real generator building `skein-codegen`. Rules:
    `tools/merge/README.md` and `temper/docs/design/protocol/tooling.md`, 4.1.
19. **The released format fixtures' check:** `tools/tiers/one-process default -p fabrig-boundary`,
    part of item 4's focused suite. Rule: `temper/docs/design/protocol/configuration/file-formats.md`, 7,
    and `tests/boundary/tests/repository/formats.rs`: each fixture in the landing base stays at its path with the
    same bytes. New files and directories pass.

## The gate's lists

Each list has one entry per line; `#` starts a comment line.

- **Packages read by path:** a package reads its own files and what the
  packages it depends on export
  (`temper/docs/design/draft/archive/own-files.md`, 2), so the packages a change reaches
  through code are the ones it can break. A test that compares a file no
  dependency brings it is that file's path reader, named on its line of
  `read-by-tests.txt` (below), and the packages a change reaches include each
  path reader of a changed path (`tools/pre-pr/README.md`).
  The repository step, which reads the whole repository, runs on every gate
  (item 4), and a read across packages that no line declares is its guard's to
  count and bring down (`tools/repository-step/README.md`).
- **`.config/gate/read-by-tests.txt`:** checkout-root globs of the inputs, under
  `docs/` (any format) or elsewhere, that tests compile in or read (`CODING.md`, 1).
  A matching change changes test inputs and runs their tests as for code; Markdown,
  and any file under a `docs/` directory, matching no glob is docs and runs none,
  so every non-Markdown input under `docs/` is listed. The branch making a test
  read such a file adds its glob; adding a line makes changes to matching files
  run the tests. After its glob, a line may name the test binaries that read its
  files by path, each by its binary id, `PACKAGE` or `PACKAGE::TARGET`, so that a
  change to one of them alone runs them (`tools/pre-pr/README.md`).
- **`.config/gate/wasm32.txt`:** package names for item 3. The branch making a
  package's wasm32 clippy pass with warnings denied adds it; the trees' status
  files name portable packages still left out. Adding a line adds that package to
  item 3's command (`skein/docs/design/testing/README.md`, 10).

## After landing

- **The slow tiers:** `tools/tiers/run TREE TIER [-- NEXTEST_ARGS...]` runs a tree's
  tier with its prerequisites; `tools/tiers/run --cpu DIR TREE TIER [-- NEXTEST_ARGS...]`
  accounts it against `tools/tiers/budgets.toml`. The hyphenated profiles in
  `.config/nextest.toml` are `browser-skein`, `live-skein`, `real-skein`, `live-smith`,
  `real-smith`, `campaign-smith`, `live-jig`, `browser-jig`, `real-jig`, `campaign-jig`,
  `process-temper`, `live-temper`, `browser-temper`, `real-temper`, `campaign-temper`,
  `conformance-hearth`, `real-hearth`, `campaign-hearth` and `campaign-skein`.
  Never in the gate. Rules: `tools/tiers/README.md`;
  `skein/docs/foundation/testing-strategy.md`, 8.1.
- **The real loop and end to end:** `tools/tiers/run TREE real`, for each of
  skein, smith, jig, temper and hearth, runs the pair `real-TREE`: the tree's
  real-loop and end-to-end tests that the focused and fuzzy suites select,
  which the gate leaves out (`tools/tiers/README.md`). They run at each
  landing on main. With `--cpu`, each layer's CPU is reported beside the
  tree's figures for it in both suites' gate tables as a warning, never red
  (`tools/tiers/README.md`); a failure is red, repaired from the
  lowest tier that shows it.
- **Campaigns:** `tools/tiers/campaign TREE [--rounds N] [--seed SEED] [--out DIR]`
  runs rounds of the tree's pair `campaign-TREE`, the fuzzy tests of the
  binaries whose sweeps take their cases from skein's seam, each round with a
  fresh campaign seed (`tools/tiers/README.md`). It replays each failing
  case alone and writes `campaign.json` and `summary.txt`, findings by
  signature, for the user to route (`tools/tiers/cli.md`, `campaign`). Each round's
  layers are reported against the tree's fuzzy ceilings as warnings, never red
  (`tools/tiers/README.md`). Campaigns run once a day, on a builder apart
  from the gate (the user, 11-26), and by hand until a runner runs them; never
  in the gate, where `tools/tiers/one-process` removes the campaign's variables
  (`tools/tiers/cli.md`, `one-process`). temper, smith, hearth, skein and jig have campaign pairs.
- **The after-landing tier:** after each landing on main, the five real
  pairs above, once its runner lists them;
  `tools/tiers/run smith live` runs `live-smith` (`smith/docs/design/testing-tiers.md`, 3),
  and `tools/tiers/run temper live -- --run-ignored only` runs `live-temper`'s
  owned-forge landing pair (`temper/docs/design/testing/live-tier.md`).
  The inputs for `live-smith` are `SMITH_LIVE`, the directory holding smith's
  ChatGPT record and Claude Code's login (smith's section 2.3); for `live-temper`,
  `TEMPER_TEST_LIVE_ANTHROPIC_KEY` (the key's file), `TEMPER_TEST_LIVE_CLAUDE` (Claude Code's
  login), `claude` on `PATH`, `TEMPER_TEST_LIVE_STORE` and a private `TMPDIR` (temper's
  section 2.7).
  On fabrig's own Forgejo, temper dispatches `.forgejo/workflows/tier-main.yml`,
  the tier `after`, at a move of main, at most one start an hour: it runs the runner's `$CI_TIER` at `temper_commit`, with
  `temper_tests` as `CI_TIER_TESTS`, and uploads `junit.xml` as the artifact `junit`.
  Where the runner writes `results.xml`, the workflow also uploads it as
  `results` (`tools/tiers/cli.md`, `results.py`, for the handoff).
- **The macOS tiers:** `.forgejo/workflows/tier-macos-e2e.yml` and
  `tier-macos-suites.yml`, on the runner label `relay`, run the runner's
  `$CI_TIER --tier macos-e2e` or `macos-suites` as tier main's runs `$CI_TIER`;
  it hands the run to GitHub's `.github/workflows/macos.yml` at the same commit
  and brings back its report (`temper/docs/design/testing/macos.md`, 9). A macOS
  red blocks nothing.
- **What red means:** a failure observed after landing is red; repair starts in
  the lowest tier that shows it (`skein/docs/foundation/testing-strategy.md`, 9).
  Over a CPU budget is red; past the wall hard limit is starved, a warning; tests
  the run did not reach are unobserved, never passed
  (`skein/docs/foundation/testing-strategy.md`, 8.1). A caller reads the verdict
  and its `unobserved` attempts through `cpu-summary`'s lines (`tools/tiers/cli.md`).

## The repository's hooks and fixture readers

- **`.temper/hooks/deliver`** checks the delivery in the worker workspace
  without compiling Rust; the close builds and tests the changed packages,
  their immediate consumers and named integration targets
  (`tools/pre-pr/README.md`). `.temper/hooks/finish` links to `deliver`.
  A checker-only Gate runs the checker's Python suite
  (`tools/pre-pr/README.md`). A goal is checked once, by its close,
  before it reaches the landing's gate.

- **`.temper/hooks/merge`:** the reference's merge job, `tools/merge/merge.py`
  (`temper/docs/design/protocol/tooling.md`, 4.1).
- **`.temper/hooks/close`:** fabrig's close command. It writes a result that
  settles nothing, `{"settled":[]}`, then runs only the delivery check's close
  scope, `tools/pre-pr/pre_pr.py --close`, which checks the goal
  (`tools/pre-pr/cli.md`; `temper/docs/design/protocol/tooling.md`, 4.2).
- **`.temper/hooks/warm`:** fetches locked dependencies and builds the base
  with `cargo nextest run --workspace --no-run` and the two Clippy commands
  above (`temper/docs/design/protocol/hooks.md`, 2). A change to it takes the
  same Gate route as a change to `deliver` or `finish`.
- **`.temper/hooks/config.toml`:** the non-executable hook time file, which sets
  the `close` timeout to 1,800 seconds (`temper/docs/design/protocol/hooks.md`, 2.3).
  A change to it takes the same Gate route as a change to `deliver` or `finish`.
- **`.config/fixture-readers.toml`:** the readers and generators of every tracked
  `**/fixtures/**` file, which the delivery check reads to find a fixture's tests
  (`tools/pre-pr/README.md`; `skein/docs/foundation/testing-strategy.md`, 8).
