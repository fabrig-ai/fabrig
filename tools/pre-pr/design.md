# The delivery check

Provisional, 2026-11-15. What fabrig's delivery hooks run when a run
delivers: the project's checks (smith's `smith/docs/design/domain/run-delivery.md`,
1.1; temper's `temper/docs/design/protocol/configuration/reference.md`), written
from `temper/docs/design/draft/delivery-checks.md`, for the goal's reds,
its flakes and its results, `temper/docs/design/draft/archive/branch-reds.md`,
for where its tests sit, `temper/docs/design/draft/archive/focused-pyramid.md`,
for the failures file, `temper/docs/design/draft/archive/pre-pr-failure-list.md`,
for the boundary packages and the fuzzy tests, the user's word of 2026-11-15,
after a landing's gate caught three reds in tests no delivery had run, for
the repository step in the boundary packages' place,
`temper/docs/design/draft/archive/own-files.md`, 6, and,
for the failures file's place in the tree and a prose-only delivery's check
with no build, `temper/docs/design/draft/archive/small-fixes-1116.md`, 1 and 3,
and, for the budgets it holds where its builder keeps main's ledgers,
`temper/docs/design/draft/test-budgets.md`, 3, and for the layers it
runs, the same draft's 4.

## 1. In one page

A worker `deliver` calls `.temper/hooks/deliver` in the implementer's
checkout, and a `finish` that delivers calls `.temper/hooks/finish`, a link
to the same hook (`temper/docs/design/protocol/hooks.md`, 2.2). It checks
current files, including staged, unstaged and new sources.
The checker creates a private Git index and object store from those files, in
a git checkout alone (*What changed*, below). Git ignore rules select sources,
and the checkout's tracked files stay included even if they match an ignore rule.
The private index starts from the checkout's own index and objects, so only
changed files are hashed, unless an entry is marked assume-unchanged or
skip-worktree. The checker rechecks the source tree before publishing its
receipt.

**What changed** is read from the checkout alone, with nothing fetched: the
paths whose present files differ from the base, committed, staged, unstaged
or new. The base is the merge base of the scope's base reference with `HEAD`
and any pending `MERGE_HEAD`, stepped past the worker's unchecked saves
along first parents (section 2). A delivery takes the
worker's landing pin, `refs/temper/landing`, else `refs/remotes/origin/main`.
A close job's pin is the goal branch itself, and its checkout rarely holds
main, so a close starts from the newest of main's published commits
(`refs/temper/counts`, read as for its budgets) that `HEAD`
holds: main as the goal last merged it. Where its checkout holds no
counts, it starts from the newest of main's goal landings that `HEAD`
holds instead; without one, it breaks (4.1). A merge of main brings main's paths in too,
which only widens the checks. With no base reference, outside a git
checkout, or at a close whose base is `HEAD` itself, the check breaks
(section 6, *Its outcome*) and names what's missing, checking nothing: the
worker's checkout is then not what it should be, and is repaired rather
than checked whole. No mode checks the whole tree.

Rust formatting runs `cargo fmt -p … -- --check` for the workspace
packages owning a changed Rust file or manifest, as the gate's format check
sees them, and `cargo fmt --all -- --check` when a rustfmt configuration,
the toolchain or the root manifest changed. A refusal
reports a file and line from rustfmt's diff and the command to apply the
edits in the implementer's workspace. Delivery also checks the counted forms
of each tree it touches, citations whenever anything changed (code cites
design, and a cited file may go), the changed paths' outward names, the
library test harnesses (section 4.2), the checker's tests when the checker
changed, empty journey overlays and the budget tables when they or the
layers changed. A format refusal returns
early. Ordinary delivery runs these checks without compiling Rust. Its
receipt is `target/temper/pre-pr-light-failures.json`.

`.temper/hooks/close` runs the close check itself, in the goal's
checkout, after settling status with `tools/close/close.py`. Close builds
and tests there, warm with the
worker's build cache, rather than in a copy. It selects the focused targets
and helpers of the changed packages and their direct dependents using the
current package map, and the test binaries `.config/gate/read-by-tests.txt`
names as path readers of a changed path (section 3), with the repository step, fabrig-boundary's test
program `repository` alone (`tools/repository-step/design.md`, 5), whenever
a code input belongs to a package. A shared input selects the packages
whose builds or tests it changes, or every package where close cannot tell
(sections 3 and 4.1). Prose reaches
tests only where `.config/gate/read-by-tests.txt` or the fixture readers
declare it. It runs the Python suites of changed Python files alone, runs the
tests through one-process and judges instruction growth at the goal's base
(section 4.1). Only candidate checks run in the snapshot. Close omits the
repository step's three tests that compare landed client layouts, retained
host-tool contracts and released format fixtures (`tools/repository-step/design.md`, 2).
At landing, those tests read the exact destination commit supplied by the gate in
`CI_GATE_LANDING_BASE`. Their current-tree validators and fixture tests still run at close.
Close reads main's published counts from the checkout's `refs/temper/counts`
alone, once a run, for its base and its budgets alike, and fetches
nothing (*Only what its checkout holds*, below). Where the checkout holds
none, close finds its base in the goal's history, runs its checks from
there, and skips the budgets' judgement alone, saying so in one line
(4.1). If the counts it holds are unavailable, the source has no commit,
or its `HEAD` holds no commit of their window, close breaks before it
builds or tests anything (4.1). The
landing gate still enforces its budget. Receipts name the snapshot tree and its
base, with `comparison` set to `changes`, or to `tree-only` with a null base
where the check found none; the destination is null, and the caller's
destination is under `requested_destination`. The landing Gate compares its
candidate's budget figures with its base (`tools/tiers/budgets.md`, 10.1).

The following sections record earlier delivery policies beside the
close's. For the current worker command, selection, formatting, tests and
receipts, this section takes precedence.

- **Only what its checkout holds.** A hook uses only what its checkout
  holds, and a need for more is fixed or relaxed, never fetched (the
  user, 2026-11-27; `temper/docs/design/protocol/tooling.md`, 2). So in
  every mode the check uses only its checkout's files and its git
  directory's history and references, beside the programs and build
  caches its environment gives it, and what it would need beyond them is
  a bug in the check. It reaches no forge and no other repository: the git it runs on
  its checkout runs with no transport allowed and no lazy fetch, its
  cargo commands run offline, and the scratch it makes holds only what it
  copies from its checkout. A close whose checkout lacks main's counts is
  relaxed rather than broken (4.1). Of the repository's hooks, `warm`
  alone may use the network (`temper/docs/design/protocol/hooks.md`,
  2.4); it runs none of this checker, which stays offline.
- **A base the worker pins.** The worker writes `refs/temper/landing`, the
  landing branch's tip as fetched at prepare, in each change producer's
  checkout and never moves it within the hold
  (`temper/docs/design/protocol/git-operations.md`, 1.3;
  `temper/docs/design/domain/worker/checkouts.md`). The check's base is
  the merge base of that reference and `HEAD`, and `MERGE_HEAD` in a merge
  (`design.md`, section 2). Without the reference it runs today's checks alone and says so.
- **What changed, and who reads it.** The packages owning a path the
  delivery changed against its base, and their direct dependents in the
  workspace (section 3). A path a merge brought in, as the merged tip
  holds it, is not the delivery's: a merge repair selects what it changes
  against both parents, never what the landing branch's own gate passed.
- **Code, docs, or both:** code inputs select the format check, counted
  baselines, clippy, and the focused and fuzzy tests; Markdown anywhere and
  every file under a `docs/` directory select citations and design size
  limits. Declared documentation inputs to tests select both (sections 3
  and 4).
- **The repository step, whatever was selected.** Every delivery that
  selects either set also runs the repository step, fabrig-boundary's test
  program `repository`, which reads files across the tree
  (`tools/repository-step/design.md`, 1). A docs-only delivery runs it
  beside citations, so a name the outward rule
  forbids (`AGENTS.md`, 1) never reaches a pushed branch unchecked
  (section 3), unless it is prose only (below).
- **Prose only, no build.** A delivery whose every changed path is
  Markdown under a `docs/` directory that no registered reader declares
  as its input (`.config/gate/read-by-tests.txt`,
  `.config/fixture-readers.toml`) runs the outward scan as a text check
  (`tools/outward/design.md`) and citations, and no cargo command at all:
  the repository step reads no such file but through the outward
  scan, which the text check gives the same verdict as the Rust test
  (section 3).
- **A binary is a process.** The focused tests, then the fuzzy tests of
  the same set, run through `tools/tiers/one-process default` and
  `tools/tiers/one-process fuzzy`: each test binary's selected tests in one
  process, one at a time, binaries in parallel, nextest only selecting and
  building (section 4).
- **The layers that replay, as the gate runs them.** One-process runs by
  default the binaries of the layers that replay, step tests and domain,
  system, machine, protocol, io and simulated worlds, with the
  repository's checks, and leaves out the real loop and end to end, which
  run after landing (`tools/tiers/layers.md`, 9;
  `skein/docs/foundation/testing-strategy.md`, 8). The check passes no
  `--layers`, so it runs what the gate runs, judges only those layers, and
  builds no real-loop or end-to-end binary. Before linking, the delivery
  omits an integration target when neither profile can select any of its
  cases, or its layer is one the run leaves out. A filter on a case
  name keeps the target whenever the name could match. Cargo must resolve
  the same build units and dependency features for every retained target;
  otherwise the delivery keeps the ordinary package build. A starved run
  is a warning.
- **The budgets, where the builder keeps main's ledgers.** With
  `TIERS_LEDGER` naming a directory that holds main's ledger for a suite,
  which `ledger()` reads, that suite's run takes it and the gate's
  verdict: a layer the delivery takes over its budget, or a test past its
  reference, refuses it, named as any failure is. Without one, the suite
  runs as before, its comparison a warning, and a line says why (section
  4; `tools/tiers/budgets.md`, 5).
- **The delivered budgets file.** A delivery that changes
  `tools/tiers/budgets.toml` validates it from the delivered tree alone.
  The gate alone refuses a raise against main's tip (section 4, check 7;
  `tools/tiers/budgets.md`, 10.1).
- **Journey files, the writer's alone.** A delivery whose own changes
  hold a journey's recording, page or file printed beside them and any
  other path is refused, and so is a nonempty `overlay.css` and a
  journey's `walk` deleted while its pages stay; a delivery of those
  files alone passes, a journey's directory deleted whole among them
  (section 4, check 8;
  `temper/docs/design/client/journey-writer.md`, 2 and 5).
- **A goal's design delivery too.** A goal run's `deliver` of Markdown
  straight to its goal branch runs the project's checks before the worker
  pushes, and a failure refuses the push with the check's output
  (`temper/docs/design/domain/forge/branches.md`, 3; smith's domain/run-delivery.md, 1.1).
  The worker pins its checkout's `refs/temper/landing` at g's tip as for a
  change, so a design delivery runs this check's docs set and the
  repository step, with no check of its own; one of status files and other
  prose under `docs/` alone is prose only, and builds nothing.
- **One hold for the check.** With `TIERS_HOLD` set, the check holds its
  build directory, and the build places its environment admits builds to,
  from before its first build to its verdict, so the executables
  one-process built are still there when it runs them and no cargo command
  of its waits for a place again (section 4; `tools/tiers/design.md`, 3).
  A hold that says it waits for a place has the check tell smith, so that
  the wait does not count against the checks' bound (smith's
  `smith/docs/design/domain/run-delivery.md`, 1.1). A prose-only delivery builds
  nothing and takes none.
- **The goal's reds, and inherited counts.** Nothing is built or tested
  at the base. A lint or test failure is inherited only when the goal's
  reds, which temper keeps and writes to `temper/reds` in the git
  directory, name it, the check waiting for that file where temper says
  it comes; the tree keeps no list of its own. A build failure is always
  the delivery's. An exceeded baseline count is compared with the base's, with
  no build; citations compare their counted findings and design sizes
  there too. Inherited failures are named and pass (section 5); every
  other failure refuses.
- **No process runs again.** A failing test is judged as it ran: delivery
  runs no test, and close runs no failing test's process again to pass
  it as a flake, since fabrig's checks can't flake (its `flakes`, `none`:
  `temper/docs/design/domain/forge/judgement.md`, 4). One-process's alone
  run of a failing test only labels its log (section 4). The check reads
  no `temper/rerun`, and its receipts keep their flake counts, at 0
  (section 6).
- **A summary last,** within a cap of its own: its verdict, then a line
  that counts the failures by class and names the failures file, then
  each failing check and test with its log's tail, then the flakes and
  the inherited ones (section 6).
- **Every failure's key kept.** Before the summary prints, it writes every
  failure it found, new, flake and inherited alike, with its key, to its
  mode's file under the checkout's root, a delivery's
  `target/temper/pre-pr-light-failures.json` and a close's
  `target/temper/goal-close-pre-pr.json`, ignored by git and outside the
  git directory, so that an agent's `read` reaches it; the file stays
  until the next completed check replaces it. Section 6 gives their
  shape.
- **Its results for temper.** Under temper's marker it writes
  `temper/check-results` at its end, passed or refused: its tree, base
  and verdict, the goal's reds it passed or failed, and its flakes with
  their logs, which the worker reports to the engine (section 6).
- **Fast on a warm checkout:** no `cargo clean`, no whole-workspace run,
  no build at the base, and the passed-tree cache keyed by tree, base, the
  goal's reds and main's ledgers (sections 7 and 8).

## 2. The base

- **With the pin.** `git rev-parse --verify --quiet refs/temper/landing^{commit}`
  names a commit: the base is `git merge-base refs/temper/landing HEAD`,
  or, where `git rev-parse --verify --quiet MERGE_HEAD` names one (a merge
  in progress: smith's domain/run-delivery.md, 1.3), `git merge-base refs/temper/landing
  HEAD MERGE_HEAD`, git's merge base of the reference with a hypothetical
  merge of `HEAD` and `MERGE_HEAD`. Where git gives several, the first it
  prints.
- **So the base is where the change starts on its landing branch:** the
  commit its branch started from, or the landing branch's tip when that
  is newer and already merged into the branch, or being merged.
- **A repair's pin is the head it repairs.** A repair, a resolution and a
  merge job name no landing branch, and the worker pins the head their
  delivery replaces instead (`temper/docs/design/domain/worker/checkouts.md`
  ): the base is that head, so a CI repair of a goal's landing into main
  checks what its own edits changed, not the goal's packages. A resolution's
  base is its branch's head before the merge, so its check selects what the
  merge and its edits change on the branch against both parents: a path
  as the merged tip holds it was checked there (section 3, *Changed
  paths*).
- **A landing's repair is pinned at that landing's base.** A repair asked
  by a landing's gate names a pin, the base that landing's round used
  (`temper/docs/design/domain/worker/checkouts.md`, *A named pin*), and is
  judged as the landing judged its change: the base is that commit once
  the repair has merged it, whichever parent of the merge it is. The
  whole diff against that base holds what the change and the repair bring
  onto it, never what the base gained since the change's source. Selection
  then sets aside merged tips' entries (section 3, *Changed paths*): an
  unchanged path from the change's head is excluded when that head is a
  merged tip. A repair that leaves the pin unmerged is judged from
  where its branch meets it, with the same selection rule. Every other
  repair keeps the head it repairs.
- **An unchecked save is stepped past.** Where the base is temper's
  unchecked save, a commit whose subject is `Unchecked: work in progress,
  saved before a question` (`temper/docs/design/domain/agent/README.md`,
  section 5), the base is its first parent instead, again until it is not
  one, or it has none: a repair resumed after it saved checks the saved
  edits with its new ones. The summary's base line names the commit
  stepped to.
- **Without it.** No reference, or no merge base: no base. The check runs
  section 4's checks 1 and 2 alone and prints one line saying why:
  `pre-pr: no base (no refs/temper/landing): the format check and the counted baselines alone`,
  or `(no merge base of refs/temper/landing and HEAD)`. A checkout outside
  temper has none until its owner makes one, as
  `git update-ref refs/temper/landing origin/main`.
- **Read, never written.** The check never moves `refs/temper/landing`.
  The worker writes it at prepare alone, and the next hold writes it
  afresh.

### Entry points

The default light check requires no goal ID, destination argument or
worker upgrade. A checkout with a landing pin uses it for the per-change
comparison. Two modes alone: delivery, with no arguments, and close,
`--close [DESTINATION]` (4.1); any other arguments break the check
before it reads anything, its line saying `expected no arguments or
--close [DESTINATION]`.

Journey file mixing and budgets-file validation are checked on each delivery.
The whole-tree empty-overlay rule applies at a goal's close too.

The checker's entry points are `.temper/hooks/deliver`,
`.temper/hooks/finish` and `.temper/hooks/close`. The non-executable
`.temper/hooks/config.toml` sets hook time limits
(`temper/docs/design/protocol/hooks.md`, 2.3). A delivery that changes an
entry point, `.temper/hooks/warm` or the time file runs the checker's own
tests; the gate's scope (`.forgejo/scripts/gate_scope.py`) uses the same inputs.

## 3. What it selects

- **The tree** is the working tree as git sees it, untracked files
  included and ignored ones not: written through a private copy of the
  index (`git add -A`, `git write-tree`), the real index untouched, as
  before.
- **Changed paths:** `git diff-tree -r --no-renames --name-only -z <base> <tree>`,
  deletions included, less each path whose entry in the tree is the one a
  merged tip holds at that path, its own or absent alike: a merge brought
  it as it stood there, where it was checked (the landing branch's own
  gate, or the delivery that put it on that branch). The merged tips are
  the commit named by `git rev-parse --verify --quiet MERGE_HEAD`, where
  it names one, then every parent after the first of each commit in
  `git rev-list --first-parent --merges --parents <base>..HEAD`, deduplicated
  in that order. So a merge's changed paths are those it changes against
  both parents: its resolution's and its later edits', and a
  path both sides changed; a merge repair of a goal's branch that took
  main in selects none of main's packages for what main brought as main
  holds it. Every reader of the changed paths below takes them so. Where
  there are merged tips, one line before the
  selection's names them, `pre-pr: merged tips: <commit> …: what they
  hold is not the delivery's`, the commits in that order joined by
  a space. What the two sides make together where no path differs from
  both is the landing's gate's (section 10).
- **Docs inputs:** every Markdown path (`.md`), anywhere, and every file
  with a `docs` directory component. Additions, edits and deletions all
  select check 5. No docs input means no full citation check.
- **Code inputs:** Rust (`.rs`); Cargo manifests and locks; rustfmt,
  clippy and Rust toolchain configuration, including under `docs/`;
  non-docs paths under a `.cargo/` directory, `.config/` and `tools/`;
  `.temper/hooks/deliver`, `.temper/hooks/finish` and `.temper/hooks/config.toml`;
  `skein/scripts/*.sh` (the boundary profile check's
  inputs); each tree's
  `scripts/old_forms.py` and `scripts/old-forms.txt`; and non-docs paths
  owned by workspace packages.
  Package ownership includes fixtures, generated goldens and build-script
  inputs of any format, without guessing from their extension. The
  tooling directories include the checks' programs, configuration and
  fixtures.
- **Declared readers:** globs in `.config/gate/read-by-tests.txt` and
  reader-bearing fixture entries' `paths` and generator `regenerate`
  paths in `.config/fixture-readers.toml` are code inputs too, even when
  they are Markdown or under `docs/`. These lists distinguish prose
  from data read by code. A package README or a drawing under `docs/`
  selects docs alone unless declared as an input. The fixture list
  classifies inputs here; it does not add package mappings to the
  selection below. A line of `read-by-tests.txt` is a glob, then,
  after whitespace, none or more test binaries that read its files by
  path, each by its binary id: `PACKAGE` for a library's own tests,
  `PACKAGE::TARGET` for an integration test target
  (`temper/docs/design/protocol/setup/owned.md temper-fetch::owned_pins`).
  The glob alone classifies, as before; the binaries are path readers
  (below).
- **Select the sets before running checks:** code inputs select checks
  1–4, docs inputs select check 5 and check 4 over the repository step
  alone (below), and both select both sets. With neither, no check runs,
  the repository step included. Docs alone read cargo metadata
  for the repository step and nothing else of cargo before check 4. Each
  selected set gets one line naming its checks and a changed input that
  selected it:
  `pre-pr: docs only: citations and design size limits (docs input …)`,
  `pre-pr: code only: format, counted baselines, clippy, focused and fuzzy tests (code input …)`,
  or a line each starting `pre-pr: code and docs:`; then, once, the
  boundary line, `pre-pr: boundary tests: fabrig-boundary::repository`,
  or `none`. With neither, print
  `pre-pr: no code or docs inputs changed`. A prose-only delivery
  (below) prints its own two lines instead of the docs-only line and the
  boundary line.
- **Prose only:** a delivery with docs inputs and no code input, whose
  every changed path, deletions included, ends in `.md` and has a `docs`
  directory component, is prose only. It runs check 5 and check 6 (the
  outward text check, section 4) and nothing else, and reads nothing of
  cargo: no `cargo metadata`, no repository step, no build, no test and
  no hold (section 4, *The hold*). Its lines, in place of the docs-only
  line and the boundary line:
  `pre-pr: prose only: outward names, citations and design size limits (docs input …)`,
  then `pre-pr: boundary tests: none (prose only)`. Its lints' and tests'
  sets are empty.
  - **Why it needs no test:** a test that reads a Markdown file by path
    or compiles it in declares it (*Declared readers*, above), which makes
    it a code input; of the repository step's tests, only
    the outward scan (`tests/boundary/tests/repository/outward.rs`)
    reads undeclared Markdown under `docs/`, and check 6 gives its verdict
    with no build (`tools/outward/design.md`, 1).
  - **Why under `docs/`:** the repository step's `cli_names` test scans
    every tracked file outside a `docs/` directory for an environment
    variable's name, Markdown included (a package's README, `AGENTS.md`,
    `DESIGN.md`), and a glob of `read-by-tests.txt` cannot name that set.
    A delivery that changes Markdown outside `docs/` stays docs only, with
    the repository step.
  - **The declarations it rests on:** each test that
    reads Markdown is declared in
    `.config/gate/read-by-tests.txt`, wherever the file lies: among them
    each command-line reference beside its crate's table
    (`skein/docs/foundation/cli.md`, 8), which its crate's reference test
    compares whole, and
    `temper/docs/design/testing/qa/setups.md`, whose recipe block the
    repository step compares. A new test that reads Markdown declares it there
    (`CODING.md`, 1).
- **The workspace's packages:** `cargo metadata --offline --no-deps
  --format-version 1` at the tree. A member's directory is its
  manifest's parent; a changed path belongs to the member whose directory
  is its longest leading run of whole path components. A path under no
  member's directory belongs to none: the root's `Cargo.toml` and
  `Cargo.lock`, a tree's `clippy.toml`, `.config/`, `tools/` and the
  docs above a crate.
- **Changed packages (C):** the members owning a changed code input.
- **Shared inputs at close:** `Cargo.lock`, the root `Cargo.toml`,
  `.config/nextest.toml`, the two toolchain paths (`rust-toolchain` and
  `rust-toolchain.toml`), and code inputs under the root's `.cargo/`.
  Close reads the head's files and package map, and reads base files
  with `git show BASE:PATH` from the checkout's own objects. A missing
  base blob, missing head file or unreadable comparison reaches every
  package. Close prints
  one line per changed shared input with the settings that moved and
  the number selected, or `pre-pr: every package: PATH (WHY)`.
  - **Lock.** A changed member entry selects that member. An added or
    changed external entry selects the members that use it, through
    other external entries where needed. A removed entry is followed
    through the base's lock. The entry's name, version and source
    identify it, and its resolved dependency edges and checksum can
    change it. Unresolved edges, ambiguous member entries and unsupported
    lock formats reach every package.
  - **Root manifest.** A change to workspace dependencies selects
    members that inherit those keys in their manifests, including
    target-specific, build and dev dependencies. A changed path entry
    also selects the member it names. Changes to `features` or
    `default-features` also select the users of the named packages
    through the base and head locks, since Cargo unifies features across
    workspace members. Changes to `workspace.lints.rust` select the
    members that inherit workspace lints. An unreadable member manifest
    reaches every package. The member list and changes to Clippy or
    rustdoc lints alone add no packages. Profile overrides for a named
    package select that member or the workspace users of the named
    external package. Other changes, including workspace package
    defaults, resolver, patches and profile settings shared by
    packages, reach every package.
  - **Cargo configuration.** In `.cargo/config.toml` and
    `.cargo/config`, named package profile overrides select as in the
    manifest. Aliases add no packages. Other settings, other files
    under `.cargo/` and both toolchain paths reach every package.
  - **Nextest.** Close compares `default`, `fuzzy`, test groups and
    top-level keys. Other profiles add no packages. It applies the
    runner's filter grammar (`tools/tiers/design.md`, 11.3) to the
    head's binary names, ids, kinds and packages. If a profile's
    default filter gives different answers on a binary, or leaves
    different predicates on its unknown test names, close selects
    that binary. Close skips overrides with a platform and aligns the
    remaining overrides in file order by content. Added, removed,
    edited or moved overrides select the binaries their filters could
    match, including matches of both versions of an edited filter.
    A changed test group selects the binaries the overrides naming it
    could match. A top-level setting outside test groups, a close profile
    added or removed, other settings shared by a close profile's
    tests, and an unsupported filter reach every package.
- **Direct dependents (D):** the members outside C one of whose
  `dependencies` entries, of any kind and any target, has a `path` and
  names a member of C by its package name.
- **Path readers (R):** a package reads its own files and what the
  packages it depends on export
  (`temper/docs/design/draft/archive/own-files.md`, 2), so C and D hold the
  packages a change can break through their code. A test that compares
  a file no dependency brings it (a design table, a committed journey,
  a script outside every package, another package's source with no
  export) is a path reader of it: the line of `read-by-tests.txt`
  whose glob matches the file names its binary
  (`tools/repository-step/design.md`, 3, *What left it*). R is, for
  each changed code input, the binaries the lines its path matches
  name: `--lib` of `PACKAGE`, `--test TARGET` of `PACKAGE::TARGET`,
  in its package's selection beside C's and D's targets, a package
  already selected whole staying whole, and a real-loop or end-to-end
  line skipped as any is. A changed path R selects counts as belonging
  to a package for the repository step (A, below). A named binary that
  is no test binary of the workspace is refused, naming the line:
  `pre-pr: .config/gate/read-by-tests.txt:LINE: BINARY names no test
  binary`; the repository step's
  `layers::every_path_reader_is_a_test_binary` refuses one at every
  gate, in the same words, whether or not a change matches its line.
  A read across packages that no line declares is the
  repository step's guard's to count (`tools/repository-step/design.md`, 4).
- **The repository step (A):** fabrig-boundary's test program
  `repository` alone, where fabrig-boundary is a member; where it is
  not, A is empty and `pre-pr: boundary package fabrig-boundary: not a
  workspace member, skipped` is printed. The step reads files of the
  whole tree by path (`tools/repository-step/design.md`, 1 and 2), so
  any change, prose included, can break it: every delivery that selects
  either set adds it, whatever its inputs, but a prose-only one (above),
  whose prose it reads only through the outward scan. It adds no
  dependents, and fabrig-boundary's other test programs, its rules'
  fixture tests, are selected as any package's are, in C or D.
- **The lints' set** is C; **the tests' set** is C ∪ D, with R's binaries
  and A's program beside them. Each is ordered by package name and passed as one `-p`
  per package. A docs-only delivery's C and D are empty: its tests' set
  is A, and a prose-only one's is empty.
- **No package selected for code:** the lints' set and C ∪ D empty,
  code still runs checks 1 and 2, printing `pre-pr: no package changed`,
  and check 4 over A. Docs still run check 5 and check 4 over A when
  selected. Without a base, section 2's fallback remains checks 1 and 2
  alone, with no repository step: selection needs a base.

## 4. What it runs

In this order, each announced by a line `pre-pr: <check> …` before it
starts and ended by `pre-pr: <check>: passed|failed|inherited, <seconds> s`.
Independent checks continue after a failure so the delivery reports their
results together. The test phases below share build prerequisites. Section 6
defines the verdict.

An optional single-retry trial moves the focused profile before formatting,
counted baselines and Clippy. A checkout-local `temper/repair-trial` in
the Git directory names one exact new focused failure in the preceding
uncached refusal in the last hour. Its base and HEAD write must match and the candidate
tree must have changed. Consume the invitation once. A known red, disabled
replay, selection error or required helper build keeps the ordinary order.
An absent case in the current listing resumes the ordinary order before
executing any tests. The runner prioritizes the existing process containing
the case, preserving its predecessors, the full profile and its ledger.
On a serial replay that reproduces that exact new failure, report the
observed results, defer the remaining checks and leave the pass cache empty.
Otherwise complete each selected profile once and use the ordinary verdict.
Record the case, tree, base, focused duration and elapsed time to a confirmed
failure, when observed, in the Git directory’s `temper/repair-trial-result.json`.

1. **The format check:** `tools/pre-pr/pre_pr.py`'s batched `rustfmt
   --check` over every workspace target, as before
   (`temper/docs/design/protocol/configuration/reference.md`). No build.
2. **The counted baselines:** `(cd TREE && python3 -I -B scripts/old_forms.py)`
   for each of skein, smith, jig, temper and hearth, against the private
   index, as before.
3. **The lints:** `cargo clippy --all-targets --message-format=json -p … -- -D warnings`
   over the lints' set. The check prints each compiler message's
   `rendered` text as it arrives, and keeps each error's key (section 5).
4. **The focused tests, then the fuzzy tests:** first `tools/tiers/one-process --out <dir>/tests
   default -p … --no-tests=warn` over the tests' set, from the tree's root,
   `<dir>` a private temporary directory removed at the end. Each test
   binary's selected tests run in one process, one at a time, and binaries
   in parallel; nextest is the front end, selecting with
   `.config/nextest.toml`'s `default` profile and building
   (`tools/tiers/design.md`, 11;
   `skein/docs/foundation/testing-strategy.md`, 8, *A binary is a
   process*). One-process runs the binaries of the layers that replay and
   the repository's checks, as at the gate, and leaves out the real-loop and
   end-to-end ones (`tools/tiers/layers.md`, 9.1). The check passes no budgets and no configuration of its own:
   the repository's `.config/nextest.toml` is read as it stands, and the
   profile's `global-timeout` is the run's only bound. one-process compares
   each layer the run measured with `tools/tiers/budgets.toml`. Where the
   check took main's ledger for the run's profile (*Main's ledgers*,
   below), it passes `--ledger LEDGER` before the profile. The run includes
   the ledger's unselected binaries in its comparison and measures new and
   flagged tests alone (`tools/tiers/budgets.md`, 5 and 8;
   `tools/tiers/references.md`, 3). Both profiles print layer budget and
   per-test CPU reference overruns as warnings. The run's exit decides:
   - **0:** passed, a starved run included (below);
   - **100:** test failures, each a `testcase` of the run directory's
     `junit.xml` with a `failure` or an `error`, named by its suite (the
     binary id) and its name, its log the case's text, but a test the
     directory's `results.json` gives the `outcome` `cancelled`: stopped at
     the global timeout, it is starved, not failed
     (`tools/tiers/design.md`, 11.6). A failure whose `results.json` test
     has `alone` `passed` ends its log with one-process's label as a line,
     `may depend on an earlier test: A, B`, the tests its `before` names,
     joined by `, `, so that a test which cannot yet share its binary's
     process is told from one that fails alone. A 100 that leaves no failure is a failure of the check
     itself;
   - **2, its output ending with the line `one-process: nextest listing
     exited with 101`:** a build failure. The listing builds the tests as
     nextest's run would (`tools/tiers/design.md`, 11.2), and nextest's
     101 is a failed build. The delivery reports the compiler output and
     skips the fuzzy listing of the same test targets;
   - **any other:** a failure of the check itself, a 2 that names no
     failed build included (a refusal or an invalid run:
     `tools/tiers/design.md`, 11.1 and 11.7).

   **Other packages' binaries** that the tests run are built first: for each
   package of the tests' set that `tools/tiers/packages.toml`'s
   `[test-binaries]` lists, the check runs `cargo build -p PACKAGE --bin BINARY`
   for each binary listed, in order, since nextest builds only the selected
   packages' own. A failed build is a build failure, and no test runs.
   `smith`'s end-to-end tests run `smith-fake-claude`'s `fake-claude`
   (`smith/docs/design/testing-tiers.md`, 3); since they run after landing,
   in `real-smith` (`tools/tiers/layers.md`, 9.2), the build serves none
   of the check's runs, and is kept while `[test-binaries]` names it.

   **A starved run is a warning** (`skein/docs/foundation/testing-strategy.md`,
   8.1). Where the directory's `run.json` has `starved` true, or
   `results.json` gives any test the `outcome` `starved` or `cancelled`,
   the check prints, after the run, `pre-pr: tests starved: <N> starved or
   cancelled, <M> unobserved, a warning
   (skein/docs/foundation/testing-strategy.md, 8.1)`, N those tests and M
   the entries of `results.json`'s `unobserved`, and the summary repeats
   the line (section 6). It refuses nothing; a failure beside it still
   refuses. A `junit.xml`, `results.json` or `run.json` the check needs and
   cannot read is a failure of the check itself.

   **No failing test's process runs again:** a failure is judged as it
   ran, its alone label included (section 1, *No process runs again*).

   **Then the fuzzy tests** of the same tests' set: `tools/tiers/one-process
   --out <dir>/fuzzy fuzzy -p … --no-tests=warn`, the same `-p` arguments in
   the same order, `.config/nextest.toml`'s `fuzzy` profile its selection
   and its `global-timeout` its only bound. It runs after the focused tests,
   including after test failures or errors of the check
   itself. A focused listing that reports a build failure prints
   `pre-pr: fuzzy tests: skipped (focused test build failed)` and leaves
   fuzzy results unobserved. An empty tests' set, a failed build of the
   other packages' binaries, or no base skips both profiles. Fuzzy tests
   reuse the other packages' binaries built for the focused run.
   - **Its lines:** announced `pre-pr: fuzzy tests …` and ended `pre-pr:
     fuzzy tests: passed|failed|inherited, <seconds> s`. Each run's end
     line judges its own failures alone.
   - **Read as the focused run is:** its exit decides as above, its test
     failures from `<dir>/fuzzy`'s `junit.xml`, keyed by binary id and name
     (a fuzzy test's name starts `fuzzy::`), a cancelled test starved, and
     its starved line `pre-pr: fuzzy tests starved: <N> starved or
     cancelled, <M> unobserved, a warning
     (skein/docs/foundation/testing-strategy.md, 8.1)`. Its failures are
     judged against the goal's reds (section 5), as they ran.
   - **Its own names** where they would be the focused run's: a build
     failure is `build fuzzy`, a failure of the check itself `check
     one-process fuzzy`.

   **Main's ledgers** (`temper/docs/design/draft/test-budgets.md`, 3): a
   builder that runs goals may keep each suite's
   (`tools/tiers/budgets.md`, 7) as `default.json` and `fuzzy.json` in the
   directory `TIERS_LEDGER` names. The check reads them once, before
   the cache's check, so the bytes the cache
   keys are those the runs are judged by (section 7):
   - **Unset or empty:** no ledger, and one line, `pre-pr: budgets:
     warnings only (TIERS_LEDGER unset)`.
   - **Otherwise,** for `default` then `fuzzy`, the file
     `<TIERS_LEDGER>/<profile>.json`, a relative directory taken from the
     tree's root, is read whole, its bytes written to
     `<profile>-ledger.json` in the check's private temporary directory,
     and that copy read by `tools/tiers/cpu.py`'s `ledger()`. It is taken
     where `ledger()` returns and its `profile` is the profile: `pre-pr:
     budgets: <profile> warnings only with main's ledger
     (TIERS_LEDGER/<profile>.json)`. Otherwise the profile has none, and
     one line says why, `pre-pr: budgets: <profile> warnings only
     (<why>)`, `<why>` one of `no <profile>.json in TIERS_LEDGER`,
     `<profile>.json unreadable: <error>`, `<profile>.json refused:
     <error>` and `<profile>.json holds the <other> ledger`, `<error>` the
     error's first line, at most 512 bytes, cut at a character's end.
   - **The copy is what a run takes,** as `--ledger`.
   - **Never a failure:** a missing or refused ledger refuses nothing;
     its line is the deployment's, which the summary does not repeat, as
     the hold's. A layer over at main stays a warning, as at the gate
     (`tools/tiers/budgets.md`, 8), and so does a test that swings alone
     at main, named with its figures in one-process's output
     (`tools/tiers/references.md`, 6), which the summary does not repeat:
     both are main's, not the delivery's.

5. **The docs:** `python3 -I -B tools/citations/citations.py --all
   --head <tree> --mark-base <base>` against section 3's private snapshot,
   including staged, unstaged and untracked documentation, `<base>` the
   check's base: section 2's at a delivery, what the change started from,
   and 4.1's at a close, main as the goal last merged it. The checker also
   enforces the design size limit for `tools/citations/sized.txt`'s trees,
   and refuses a design document that crosses the 48 KB mark since that
   base (`DESIGN.md`, 5; `tools/citations/README.md`). It reads the base's
   trees and the base sizes of changed documents the mark could refuse,
   from the checkout's own objects, which the snapshot's repository
   borrows whether or not its index was seeded from the checkout's. It
   fetches nothing. If the checkout lacks a document's base blob, the
   checker warns and holds the document to the limit alone: the deliveries
   into the goal held the mark against their own bases. A docs-only
   delivery runs no formatter, counted baseline or clippy,
   and check 4 over the repository step alone (section 3), before this
   check. A code-only delivery runs no full citation checker; smith's
   counted `comment:dead_citation` baseline still checks Markdown path
   existence in Rust comments as part of check 2, as before
   (`tools/old_forms/README.md`).
6. **The outward names,** for a prose-only delivery alone (section 3):
   `python3 -I -B tools/outward/outward.py` from the tree's root, with
   section 3's private index as `GIT_INDEX_FILE`, so that it scans the
   delivery's tree as the snapshot holds it, untracked files included and
   ignored ones not (`tools/outward/design.md`, 2 and 3). It runs after
   check 5, announced `pre-pr: outward …` and ended `pre-pr: outward:
   passed|failed|inherited, <seconds> s`. Its exit decides:
   - **0:** passed;
   - **1:** the scan found a name: one failure, its log the scan's
     output, the verdict's lines (`tools/outward/design.md`, 3). It stands
     for the Rust test the delivery does not run, and is named and keyed
     as that test's failure would be: `test fabrig-boundary::repository outward::no_file_names_the_lab`,
     binary id `fabrig-boundary::repository`, name `outward::no_file_names_the_lab`,
     so that a goal's red naming that test
     inherits it (section 5) and the failures file keys it as a test
     (section 6);
   - **any other:** a failure of the check itself, `check outward`, its
     log the scan's output.
7. **The budgets file.** When section 3's changed paths include
   `tools/tiers/budgets.toml`, the driver reads it and `tools/tiers/layers.toml`
   from the private snapshot's tree alone. It calls `tools/tiers/cpu.py`'s
   `budgets()` once with those files. A valid file passes, including a
   delivery of that file alone. A file read error or a refusal by
   `budgets()` produces one failure, `budgets`, with the error and the
   module's repair line when defined (`tools/tiers/budgets.md`, 10.1).
   It announces `pre-pr: budgets …` and ends with
   `pre-pr: budgets: passed|failed, <seconds> s`. The gate alone compares
   figures and refuses raises against main's tip.
8. **The journey files,** for every delivery, with a base or none: the
   driver's own reading of git, after every other check, announced
   `pre-pr: journeys …` and ended `pre-pr: journeys: passed|failed,
   <seconds> s`. It starts no program of the check's, takes no hold and
   selects nothing. A written file is
   `temper/docs/design/client/journey-writer.md`, 2's: under
   `temper/docs/design/client/web/journeys/` or
   `temper/docs/design/client/tui/journeys/`, a journey directory's
   `recording` or a page of it, `NN.html` or `NN.txt` with two digits or
   more, or, at either root, `skein-ui.css`, `journey.js`, `theme.css`,
   `tui-journey.js` or `looks.html`, the render check's verdicts.
   - **The delivery's own paths:** with a base, section 3's changed
     paths, which already leave out each whose entry in the tree is the
     one a merged tip holds at that path; without a base,
     the paths the tree changes against `HEAD`, staged, unstaged and
     untracked. A deleted path is among them.
   - **A journey's directory deleted whole** is written files too: where
     the delivery's own paths hold `ROOT/D/walk`, ROOT either root and D
     a directory directly under it, and the tree checked holds no path
     under `ROOT/D/`, every own path under `ROOT/D/` is a written file,
     its `walk`, `README.md` and `scripts.json` among them. So a journey
     retired passes alone or beside other written files
     (`temper/docs/design/client/journey-writer.md`, 2), and beside any
     other path is a mixture.
   - **Refused,** one failure, `journeys`: those paths holding a
     written file and any path that is not one; a tree whose
     `overlay.css` under either root holds a byte; or an own path
     `ROOT/D/walk` that the tree checked lacks while it holds a written
     file under `ROOT/D/`, a walk deleted while its pages stay, which no
     run removes. Its log names the written files, the first twenty and
     then a count, one other path, each nonempty overlay, and each such
     walk, `ROOT/D/walk deleted while its pages stay: delete the
     journey's directory whole, or keep its walk`, and ends with the
     repair: `a journey's
     recording, pages and the files beside them are written on main by
     the journeys' writer alone (AGENTS.md, 3): restore them with git
     checkout BASE -- PATH..., and compare pages by cargo run -p
     temper-client-walk -- print --out DIR in your own tree`, BASE the base or
     `HEAD`. It is the delivery's own, never inherited (section 5).
   - **Passed:** none of these; a delivery whose own paths are written files
     alone among them.
   - **At a goal's close:** only the whole-tree overlay rule applies;
     neither mixed paths nor a deleted walk is judged again.
9. **The merge job's tests,** where section 3's changed paths include
   `.temper/hooks/merge` or a path under `tools/merge/` other than its
   `README.md` and `codecs.txt`: `python3 -I -B tools/merge/test_merge.py`
   from the tree's root, after check 7 and before check 8, announced
   `pre-pr: merge …` and ended `pre-pr: merge: passed|failed, <seconds>
   s`. Its test with the real generator builds `skein-codegen` under the
   check's hold (`tools/merge/README.md`). Its exit decides:
   - **0:** passed;
   - **any other:** one failure, `merge`, its log the tests' output. It
     is the delivery's own, never inherited (section 5): it runs only
     for a delivery that changes the job.

**The environment** is the check's, with `TEMPER_INTERNAL_BUNDLE=none` set where it
is unset (`CODING.md`, 2), and `TIERS_LEDGER` removed, as `TIERS_HOLD` is
(below), so that no test running a check of its own reads the builder's
ledgers. Builds and tests do not inherit the snapshot's
private index; their scratch repositories keep their own indexes. No
`cargo clean`, no `--workspace`, no network
fetch beyond what cargo's own configuration does.

**The hold.** With `TIERS_HOLD` set, the check takes the build directory's
hold as `tools/tiers/design.md`, section 3 gives it, once: after the
passed-tree cache has not answered (section 7), before its first cargo
command (the first `cargo metadata`), and kept to its verdict, the cache's
record written, whatever the checks ended in. Every check runs under it
with the setting removed, so one-process, check 4, takes none of its own,
and the check's builds and the executables they built are one hold, not one
claim per cargo command: an environment that lends a build directory only
while a cargo command runs could otherwise reclaim it after one-process's
listing has built the tests and before their processes start. So too the
build places an environment admits its builds to, a limit on builds at
once: one admission for the check, not one wait per cargo command, where
the hold takes them (`tools/tiers/design.md`, 3). A hold that says it
waits for them before it holds them has the check tell smith so on its
stderr, `smith-check: waiting` at the first such line and `smith-check:
admitted` once held or gone, so that the checks' bound counts only the
time the check holds its places (smith's
`smith/docs/design/domain/run-delivery.md`, 1.1, *A wait for what a check
needs*); the 1,800-second figure a deployment sets stays as it is. A cache hit
takes none, nor does a prose-only delivery, whose selection reads git
alone and which runs no cargo command (`design.md`, section 3). A hold that fails prints its warning, `pre-pr: hold: <why>;
going on unheld`, and refuses nothing; the summary does not repeat it, since
it is the deployment's, not the delivery's. Killed, the check releases the
hold by its death (`tools/tiers/design.md`, 3).

### 4.1 The checked close

The affected builds from shared inputs join C, so their direct
dependents follow as for a changed manifest (section 3). The affected
nextest binaries join the test selection at their own targets and add
no dependents. Both join the selection from changed paths. The
focused and fuzzy runs each apply their own profile to that selection,
with later-tier targets omitted as usual. A whole-package selection
includes examples and benches with `test = true` as test targets.
Delivery and the landing gate keep their own selection.

Close defaults `CARGO_INCREMENTAL` to `0` so builders can reuse compiler
outputs from the non-incremental delivery and landing builds. A caller
that sets it explicitly keeps its value.

Run the focused packages' selected targets in one `tools/tiers/one-process
--out DIR default --offline --locked --no-tests=warn -p … -E …`,
each package's targets named in the filterset, so that the selection builds
in parallel and its binaries run side by side; a run per group of identical
target flags paid a build, a listing and a serial pass each. Each DIR is fresh under Cargo's target
directory. Helper builds and `cargo check` keep their commands. The final
128 bytes preserve the compiler diagnostic or the first failed or crashed
case and its panic site and message from `results.json` where available.
Then the same selection's fuzzy tests run in a second run, `… fuzzy …`,
with the same filterset (each profile's `default()` is its own filter), and
each profile's layers are judged against main's published counts for that
profile and its `gate.<profile>` table.

**Every failure at once.** A close names every failure its selection
holds, so that one repair can take them all; nothing it finds stops what
comes after it:

- **Both runs whole.** Neither run passes `--fail-fast`: each runs its
  whole selection, a failing test's alone run included
  (`tools/tiers/design.md`, 11.6), and the fuzzy run follows the
  focused one whatever that ended in: passed, failed, broke or built in
  part.
- **No check before them stops them.** A format refusal, an old-forms
  count, a helper build or `cargo check` that fails leaves the checks and
  runs after it to go on. A helper binary that fails to build
  (`tools/tiers/packages.toml`'s `[test-binaries]`) leaves out of both runs
  the packages whose tests run it.
- **A build failure leaves out only what can't build.** A listing that
  fails to build (section 4, check 4, exit 2) goes on without what failed:
  the workspace packages its output's `error: could not compile `NAME``
  lines name, with each package of the run's selection that depends on
  one of them, directly or through others, are left out, and the run is
  made again over the rest in a fresh DIR, until a listing builds, nothing
  is left, or a listing names no package not already left out, which ends
  the profile's run. Cargo ends a failing build once its running jobs
  end, so each listing may find one more; what built is cached, so a
  listing made again builds only what it did not. The profile fails as
  `build` (`build fuzzy` for the fuzzy run), one failure for each
  compiler error its listings printed (section 6, *Compiler errors*),
  the first carrying as its log each failed listing's output in turn,
  then the line `left out, unbuilt: A, B`, the packages left out. The fuzzy run
  selects the packages the focused run's last listing built and goes on
  the same way. A selection with nothing left skips its run, as an empty
  tests' set does.
- **Budgets on a whole pass only.** The budgets are judged once every
  step has passed and nothing was left out, as before: a failing or
  partial run's counts measure no goal.
- **The record's order.** The close's record (`goal-close-pre-pr 1`,
  the failures file's form for a close, section 6) lists every failure in
  the order the checks found it: the checks before the runs, then the
  focused run's, then the fuzzy run's. The typed refusal names the new
  ones in that order, those that fit and a count of the rest (below), and
  so do the close change's hold words within their bytes. The goal is
  sent every name the refusal carries, in that order, within its message
  bound (`temper/docs/design/domain/forge/change/repairs-releases.md`, 1).
- **Delivery keeps its own.** Only close mode changes: a delivery's runs,
  and the passed-tree cache, which a close never reads (section 7), are as
  sections 4 to 7 say.

*Its deadline.* The close job's ten minutes
(`temper/docs/design/domain/worker/jobs.md`) hold. A passing close already
runs both runs whole, since no failure stops it, so a refused close
running whole takes what a pass of the same tree takes, plus one alone
run for each failing test and, after a build failure, the listings made
again, which build only what did not: wherever a pass of the goal fits
the deadline, its refusal does too. On goal 13656's head a whole close
took 71 s, its fuzzy run 19 s of them (2026-11-23). Turned down: a wall of
the close's own before the deadline, which would make a run past it a
starved pass, a warning, where the job's deadline makes it a check that
broke and is tried again.

*Why* (the user, 2026-11-27, an experiment): a close that stopped at its
first failure named only the failures that had started before it, so a
goal was repaired one red at a time and checked again each time. Of the
lean goals that ended from 2026-11-24 19:00Z, 19 took ten or more final
checks, one 104, and goal 17897 needed nine repairs after its seven
planned changes; closing was 26% of all goal time, 34% since the release.
It is read after landing, on the reference deployment, by the same
figures for the goals that end after it: the close checks per goal, the
repairs after the planned changes, and closing's minutes and share of
goal time. One-process keeps `--fail-fast`, which the close no longer
passes, so the experiment can be undone by one flag.

Close reads main's published counts first, before any build or test, as
its base does (section 1): `refs/temper/counts` in the goal's checkout,
and nothing else, and finds its base in their window
(`tools/tiers/budgets.md`, 7.1). Counts it holds but can't judge by (no
source commit, counts marked unavailable, an invalid window) and
a `HEAD` holding no commit of their window, a goal older than main's last
twenty landings, are not judged: close breaks at once (section 6, *Its
outcome*), naming which, and for the second asks for an update from
main, as it does for a source whose ancestry is too incomplete to find
its base in (`source ancestry is incomplete`). Where its job asks, those
two are typed as its outdated finding (*Its typed refusal*, below),
which the goal's closer answers with the goal's catch-up from main and
a close again, once
(`temper/docs/design/domain/forge/branches-closer.md`, 1, *A close found
outdated*). Neither refuses nor passes with a warning, since a refusal holds
until the goal's branch or main moves
(`temper/docs/design/domain/forge/change/repairs-releases.md`, 1), and
none may stand on counts that weren't there yet; a check that broke is
tried again in its job's class (the goal's requester, 2026-11-25). After
the focused steps pass, the budgets are judged at that base. A profile
missing from the counts, and instruction counting this machine can't do,
warn with their reason and give no verdict, the gate judging.

**Without main's counts.** A checkout with no `refs/temper/counts`, or
one whose `counts.json` is no version 1 file that `tools/tiers/counts.py`'s
`read` takes, holds no counts. Close is then relaxed rather than broken,
and fetches nothing, since the landing gate judges the budgets anyway
(the user, 2026-11-27):

- **Its base** is the newest of main's goal landings that `HEAD` holds:
  a merge whose message carries a `Goal:` trailer, which temper writes on
  a merge only into a repository's main
  (`temper/docs/design/protocol/tooling.md`, 4, `message`), naming a goal
  other than the close's own; newest in that no other such merge `HEAD`
  holds descends from it. The close's own goal is the `goal` of
  `$TEMPER_JOB/request.json` where that file reads as the close's request
  (`temper/docs/design/protocol/tooling.md`, 4.2); without one, none is
  set aside. That is main as the goal last merged it, or an older commit
  of main where main's newest landings there are of no goal, which only
  widens the checks. It is never the goal's own commit: an older merge
  into a goal's branch may carry its change's goal, the close's own,
  which is set aside, and another goal's such merge is in `HEAD` only
  below that goal's landing into main. The base line names it `main's
  newest goal landing in HEAD`. With none, close breaks as with no base
  (section 1): `no base: main's counts are not in this checkout, and HEAD
  holds no other goal's landing into main`.
- **Its checks** are selected and run from that base as with counts.
- **No budget verdict:** before any build it prints one line,
  `pre-pr: WARNING: budgets not judged at close: main's counts (refs/temper/counts) are not in this checkout; the landing gate judges them`,
  and judges no layer. Nothing else of the check changes, and its
  refusal's `counts` is `null`.

In each layer measured, replace the base counts of binaries measured whole
with the sum of their `tests` and `fresh` processes. Carry forward the other
binaries' base counts. Apply the growth allowance, new move credit and the user's accepted level
from `tools/tiers/budgets.md`, 8, using the base's counted binaries for the CPU
sum. Growth beyond the allowance or a crossing of the instruction ceiling
(or the accepted level if higher) refuses as `budgets`, with the layer counts, growth, allowance, largest
growing binaries and repair line, when it passes the allowance or the
ceiling by more than 3% of the layer's base; within that margin it is a
warning and the landing gate judges. Close and the gate count some binaries
differently (cargo-spawning boundary tests about 7% lower, client worlds up
to 22% higher, 2026-11-23), so a layer's sum can swing about 2% between
them, and a red at close is one the gate would also give.
For now (the user, 2026-12-01, as at the landing gate), budgets warn at
close: `CLOSE_BUDGETS_WARN` prints what would refuse, after
`budgets: past the allowance at close, a warning while budgets warn:`,
and refuses nothing. Set to `False`, close refuses as above.

**Its typed refusal.** Close exits as any check does (section 6): 0
passed, 1 refused or broke. A worker that carries a close's typed
refusal sets `TEMPER_CLOSE_REFUSAL=3` in the job's environment
(`temper/docs/design/protocol/tooling.md`, 2 and 4.2); with exactly that
value, and in close mode alone:

- **Refused,** it writes its refusal over the job's
  `$TEMPER_JOB/result.json`, the settlement's result, once its record
  (`goal-close-pre-pr 1`) and summary are out, and exits 3.
- **Broke,** it exits 2 and leaves the result as settlement wrote it.
- **Passed,** it exits 0, and settlement's result stands.
- **A refusal it can't write** (no `TEMPER_JOB`, a write that fails) is
  an error of its own: it exits 2.

A worker that carries the outdated finding sets `TEMPER_CLOSE_OUTDATED=3`
too; with exactly that value, in close mode alone, whatever
`TEMPER_CLOSE_REFUSAL` holds, a close not judged because its `HEAD`
holds no commit of the counts' window, or because its ancestry is too
incomplete to find one, prints its line as before, writes its finding
over `$TEMPER_JOB/result.json` and exits 3:
`{"outdated":{"head":H,"why":W}}`, H the commit its checkout's `HEAD` is
at, W `window` or `ancestry`, compact JSON with members in that order,
ending in a newline (`temper/docs/design/protocol/tooling.md`, 4.2). A
finding it can't write is an error of its own, exit 2, as a refusal's
is. Without the value, it breaks as above. Counts it can't read for any
other reason are no finding: an update from main brings none.

The refusal is the tooling protocol's form
(`temper/docs/design/protocol/tooling.md`, 4.2),
`{"refused":{"head":H,"tree":T,"base":B,"counts":C,"failures":[NAME],"more":N}}`:
H the commit its checkout's `HEAD` is at, the goal's tip it settled (the
record's `goal_head`); T and B the record's tree and base, B `null`
without one; C the commit `refs/temper/counts` names in its checkout
where it read main's counts there, else `null`, none read; each NAME a new failure's `name` as the record
lists it, in its order, flakes and inherited ones left out. It is compact
JSON, `,` and `:` with no spaces and ASCII escapes, members in that
order, ending in a newline, at most the bytes `TEMPER_CLOSE_RESULT_BYTES`
names, or 512 where it is absent or not a whole decimal number of at
least 512. The names that fit are kept whole, in order, the first that
doesn't and every one after it omitted and counted in `more`, which is
absent when none is. The requester decided on 2026-11-27 to let the goal
hear more failures at once without losing workers that still take 512.

**Nothing is replayed.** A refusal finishes the close job with its
verdict and holds the close at once, spending no try, and a released
refusal checks again only once what it judged has moved
(`temper/docs/design/domain/forge/change/repairs-releases.md`, 1). So the
cache of hard refusals each worker kept under
`~/.cache/fabrig-pre-pr/close/` is retired: close reads and writes
nothing there, and leaves what an earlier build left.

### 4.2 The library harness

After the outward names, `harness` checks each workspace library whose
manifest or `src/` changed. A whole-tree outward, formatting or close
selection checks every library. The driver shares one Cargo package map
between formatting, selection and this check, and searches the selected
libraries' Rust sources with one `git grep`. A `#[test]`, `#[tokio::test]`
or `#[cfg(test)]` marks a library as holding unit tests. A source at the
root of a separate target or under `src/bin/` belongs to that target.

A library with no test marker must say `test = false` in `[lib]`. A
library with a test marker must keep its test program enabled. Each
refusal names the package and the setting to fix. A library whose unit
tests can't yet have a program of their own is kept off by name, with why,
in `HARNESS_KEPT_OFF`: `skein-playground-world`, whose suite compiles its
`src/site/server.rs` too, a source the repository step refuses to share
between two test programs. The check ends with
`pre-pr: harness: passed|failed, <seconds> s`.

## 5. Inherited failures

Only selected checks contribute failures. The format check runs within
the code set: its failures are never inherited. Nothing is built or
tested at the base: a lint or test failure goes back to the delivery
unless the goal's reds name it, and a build failure always does, so a
failing delivery costs no base build (section 8). The comparisons that
need no build stand as they are: a red base's exceeded counts, broken
citations and oversized documents refuse nothing the delivery did not
cause.

- **An exceeded baseline count** is keyed by tree and form, with its
  current count and recorded limit. The base runs check 2 only for the
  trees with exceeded counts, in the kept base worktree below. A count
  can be inherited only with a base. A count is inherited when the base exceeds that form too,
  the head's count is no greater, and its excess over the limit is no
  greater. A rising count, a newly exceeded form or a tighter limit that
  increases the excess refuses. Each count is judged separately and
  named as `old-forms <tree> <form>`; a malformed baseline or a tool error
  cannot be inherited from an exit code alone.
- **Citations and design sizes** are checked on the delivery snapshot alone.
  A broken citation or an oversized design document in that snapshot refuses
  delivery. The 48 KB mark is judged against the check's base, so a
  crossing it refuses is always the delivery's own, and none is inherited.
  Check 5 needs no history beyond its base; it reads the base's trees
  and the sizes needed for the mark.

- **The base's worktree** is `<git dir>/temper-pre-pr/base`, a detached
  worktree (`git worktree add --detach --force`), made at the first
  exceeded count and kept; each later need moves it with `git checkout
  --detach --force <base>` then `git clean -ffdxq`. It holds check 2's
  base runs alone, without the private index (`GIT_INDEX_FILE`): no cargo
  runs in it, so the head's target directory and the timestamps of either
  checkout's files stay as they are. It is not made for a lint, test or
  build failure.
- **The base's target is its own.** Every program the check starts in
  the base's worktree has `CARGO_TARGET_DIR` set to `<git
  dir>/temper-pre-pr/target`, whatever the check's environment named or
  left unset: beside the worktree, so its `git clean` keeps it, made when
  first needed and kept, and never the head's. Nothing of the check
  builds there, but a build at the base, by whatever runs one, must never
  share the head's target: cargo judges an output fresh by file times,
  against dep-info paths relative to each package, so two trees of one
  workspace in one target can each take the other's outputs, and a check
  then passes or fails on the wrong build. A deployment whose cargo gives
  a workspace's paths one target keeps the setting the check makes, or
  keys this worktree to a target of its own
  (`temper/docs/design/domain/worker/agent-processes.md`, 1).
- **The goal's reds,** which temper keeps and its worker writes at each
  check's start (`temper/docs/design/domain/forge/reds.md`, 5), are
  `temper/reds` under the git directory, at `git rev-parse --git-path
  temper/reds`; temper's marker beside it is `temper/reds-wait`. They are
  the only entries the check counts:
  - **Waited for:** where `temper/reds-wait` is one line,
    `temper-reds-wait 1 MS`, MS from 1 to 600,000, the check waits, first
    of all, before the cache's check, until `temper/reds` exists, looking
    every 50 ms, at most MS milliseconds. With no marker it waits for
    nothing; a marker of another form is no marker, and one line says so,
    `pre-pr: reds: ignored temper/reds-wait (malformed)`.
  - **Read once,** right after the wait, before the cache's check, whole
    or not at all: the bytes read are the ones the cache keys and the
    judgement counts (section 7). A file of more than 2,097,152 bytes is
    oversized and not read.
  - **Its form:** the first line exactly `temper-reds 1`, then each line an
    entry of one of two forms, matched exactly, case included, with no
    prose and no trailing whitespace; a final line feed is optional and an
    empty file is malformed. A file of the header alone is no reds. The
    forms:
    - `- test <binary id> <name>`: a failing test, keyed as below: its
      binary id, which holds no whitespace, then a space and its name, the
      rest of the line;
    - `- lint <package> <code> <file>`: a lint error, keyed as below
      without its message: its package and lint code, neither holding
      whitespace, then a space and its file, the rest of the line. An
      error with no lint code has no entry.
  - **No reds, and why:** a missing, malformed or oversized file counts
    no entry, and one line says which: `pre-pr: reds: none (temper/reds
    not written within MS ms)` where the marker said to wait, `pre-pr:
    reds: none (temper/reds malformed at line L)`, `pre-pr: reds: none
    (temper/reds oversized: B bytes)`. With no marker and no file it
    prints nothing, as a checkout outside temper has none. A file read
    prints `pre-pr: reds: <N> entries (temper/reds)`.
  - **No cap of its own:** temper bounds the file (`forge.branch_reds`).
- **No list in the tree:** the tree keeps no known reds of its own
  (`temper/docs/design/draft/archive/branch-reds.md`, 8). A file a branch still
  carries from before, its lines of the entries' forms included, is not
  read, counts nothing and prints nothing: a failure only it names is the
  delivery's.
- **A lint error** is keyed by its package's name, its lint code (empty
  for a compiler error without one), its primary span's file, relative to
  its worktree's root, and its message; never by line or column. It is
  inherited when a `- lint` entry gives its package, code and file,
  whatever its message; otherwise it is the delivery's.
- **A failing test** is keyed by its binary id and its name. It is
  inherited when a `- test` entry gives both; otherwise, failing at the
  base or not, it is the delivery's. The outward text check's failure is
  keyed as its Rust test's (section 4, check 6) and judged so.
- **A build failure** (section 4's, `build` or `build fuzzy`) is always
  the delivery's, whatever the goal's reds hold; so is a failure of a
  check itself (`check clippy`, `check one-process`, `check one-process
  fuzzy`, `check outward`, `check selection`).
- **A starved test** is neither failed nor inherited: section 4's warning
  names it, and it refuses nothing, named by an entry or not.
- **No flake is found:** no failing test's process runs again (section
  1, *No process runs again*), so a failing test is judged as above, and one that depends on
  an earlier one stays the delivery's. The summary's and the files' flake
  class stays in their forms, empty (section 6).
- **A base run that cannot run** (the worktree cannot be made, or a
  tree's `scripts/old_forms.py` fails of itself at the base): the
  exceeded counts stay the delivery's, and the summary says why the base
  could not judge them. The candidate's citation check and
  the goal's reds still stand.
- **Inherited never refuses:** each is named in the summary, with the
  base for a count and with the file for a goal's red, and
  the delivery passes on them.

## 6. Its output

- **As it goes:** section 3's selection lines, each selected check's
  announcement, then what its tools print,
  so a stopped check's tail shows where it was (smith's domain/run-delivery.md, 1.1).
- **The summary, last,** at most 8,192 bytes. The cap is pre-pr's own,
  apart from what the host keeps: smith keeps a longer tail of a check's
  output (smith's `protocol/limits.md`, `shell_tail`, 48 KiB by default),
  but a session may later fit those words to a shorter prefix, so the
  summary's start is what survives, and what must never be lost comes
  first:
  - `pre-pr: passed`, `pre-pr: refused` or `pre-pr: broke` (*Its
    outcome*, below), with the base (`base <id>,
    merge base of refs/temper/landing and HEAD`) or that there was none;
  - the failures line, naming the failures file (below) and counting
    its entries by class, the same counts as the file's:
    `failures: <N> new, <F> flakes, <I> inherited, <B> broke; every key in
    <file>`, `<file>` the mode's failures file, its path from the
    checkout's root, as an agent's `read` takes it in its workspace
    (smith's `smith-protocol-machine` refuses any path with a `.git`
    part, and the check names no such path). Where the file could not be
    written: `failures: <N> new, <F> flakes, <I> inherited, <B> broke; not written
    to <file>: <error>`, `<error>` the
    error's first line, at most 512 bytes, cut at a character's end;
  - the sets: `lints: <packages>`, `tests: <packages>`;
  - section 4's starved lines, the focused run's then the fuzzy run's,
    each where its tests starved;
  - why the base could not judge an exceeded count, where it could not
    (section 5).

  The first two lines are kept whole; what follows them before the first
  failure is cut to keep these lines within 4,096 bytes, at a
  character's end, so that a large set leaves room for a failure and the
  count. Then:
  - for each failure this delivery made: its check (`format`, `old-forms
    <tree>`, `clippy <package>`, `test <binary id> <name>`, `build`,
    `build fuzzy`, `check <name>` for a check that failed of itself; a
    command says what failed, since a typed refusal carries names alone:
    `Python tests <suite>: <its first FAIL: or ERROR: line, else its log's
    last line>`, `build check: <rustc's code, place and message>`, each at
    most 200 bytes, read from the stream as it passes; a build that fails
    on compiler errors makes one failure for each, *Compiler errors*
    below), then the last lines
    of its log: a test's JUnit output, with its alone label last where it
    has one, an error's rendered text, a tool's
    output; each at most 1,536 bytes, cut at a line's start and marked
    `[… N bytes cut]`; a failure that carries its name alone is that
    line and nothing after it;
  - then each flake (section 5): `flake: test <binary id> <name> (failed
    under load; passed when its process ran again: <K> tests, <seconds>
    s)`, then its first run's log as a failure's, within the same bound;
  - then each inherited failure, one line each: a goal's red as
    `inherited: test <binary id> <name> (red, temper/reds)` or
    `inherited: clippy <package> <code> <file> (red, temper/reds)`,
    or an exceeded count as `inherited: old-forms <tree> <form>`;
  - then each error of the check's own (*Its outcome*): `broke: check
    <what>`, `<what>` the step it was in (`workspace checks` for an
    exception of its code, the helper's name for one it couldn't run),
    then the error's text within the same bound;
  - past 8,192 bytes, the failures it has not room for are counted in
    one line, `[… N more failures]`, the first kept whole; the
    failures file holds each of them.
- **Compiler errors,** every one named, so that one repair can take them
  all: a close that named only rustc's first error was repaired one error
  at a time, and checked again for each (the user, 2026-12-01, once the
  landing gate's log named every one, `.config/gate/README.md`). A
  build's output passes through the check line by line, as it always
  has, and the check keeps each error as it passes: nothing runs again
  or for longer.
  - **An error** is a header line, `error[CODE]: MESSAGE` or
    `error: MESSAGE`, and its place, `FILE:LINE:COL`, from the first
    `--> ` line among the three after it, before a blank line or the next
    `error` or `warning` header ends the search. A header with no place
    there is no error, and neither is cargo's own `error: could not
    compile …`, which has no place of its own: it names nothing and takes
    no error's place, though, as any header, it ends the search of the
    one before it.
  - **Once each:** an error printed again, as when a library and its
    tests build the same file, is kept once, where it was first printed,
    keyed by its code, message and place.
  - **A failure each,** in the order rustc printed them, each new, the
    candidate's, its key `null`, as the single one was. A failed `build
    check` makes `build check: rustc CODE FILE:LINE:COL: MESSAGE`, or
    `build check: rustc FILE:LINE:COL: MESSAGE` for an error with no
    code. A test listing that fails to build (section 4.1) makes them
    for its profile, from each failed listing's output in turn, an error
    kept once across them: `build: rustc …`, `build fuzzy: rustc …`. A
    name is cut only by its 200 bytes. The first failure carries the
    build's log, as the single one did, and the close hold's line, its
    own error's `rustc …` text within that line's 127 bytes; each after
    it carries its name alone, so the summary prints one log once. An
    error kept by one build check is not compared with another's.
  - **None found,** where a failed build printed no error with a place,
    the single failure stands as it was: `build check: rustc CODE:
    MESSAGE` from the first coded error, else `build check` alone; a
    listing's `build` or `build fuzzy`, its close hold's line the first
    coded error, else the first `error: ` line, else its log's first
    line.
  - **Bounds hold:** the refusal names them as it names any new failures
    (section 4.1, *Its typed refusal*): those that fit whole, in order,
    and the rest counted in `more`; the summary holds its 8,192 bytes.
- **The failures file** holds every failure the run found, new, flake
  and inherited alike, so that a key the summary had no room for is
  still there to read once the run's directories are gone:
  - **Where:** each mode's own path under the checkout's root, a
    delivery's `target/temper/pre-pr-light-failures.json` and a close's
    `target/temper/goal-close-pre-pr.json`, the checkout's root being
    the directory the check runs from (`git rev-parse --show-toplevel`):
    in a linked worktree, that worktree's root, so each worktree has its own. It is that path whatever cargo's
    target directory is (`CARGO_TARGET_DIR` does not move it), and the
    repository's `.gitignore` ignores `/target/`, so the file is never in
    the delivery's tree, the snapshot or a commit. It is outside the git
    directory because an agent's `read` refuses any path with a `.git`
    part (`smith/crates/smith-protocol-machine/src/files.rs`, `check`),
    and smith keeps that guard: an exception naming this file would put
    the application's knowledge in the kit
    (`temper/docs/design/draft/archive/small-fixes-1116.md`, 1). It is written
    to a temporary file beside it, renamed over it,
    `target/temper/` made where it is missing, so a reader sees one
    check's file whole. A file an earlier check left in the git
    directory, at `temper/pre-pr-failures.json`, is neither read nor
    removed. temper's own files, `temper/reds`, `temper/rerun` and
    `temper/check-results`, stay in the git directory (sections 5 and 6).
  - **When:** after the checks and before the summary prints, by every
    run that prints a summary, passed, refused or broke, with no failure as with
    hundreds, with or without temper's marker; and by a cache hit, marked
    as one (section 7). A run stopped, interrupted or failed before its
    summary writes none, so the last completed check's file stays until
    the next completed check replaces it.
  - **Its form:** one JSON object in UTF-8, text as itself, non-ASCII
    included (a string no UTF-8 can hold, a lone surrogate, keeps its
    `\uXXXX` escape). Its members before `failures` and the list's
    opening on the first line, each failure on a line of its own, and
    `]}` on the last, so that it reads and searches by line:

    ```
    {"form": "pre-pr-light-failures 1", "tree": "<tree>", "base": "<base>", "cached": false, "verdict": "refused", "counts": {"new": 2, "flake": 0, "inherited": 1}, "comparison": "changes", "scope": "light", "failures": [
    {"class": "new", "name": "test A::rules rule_00", "key": {"kind": "test", "binary": "A::rules", "test": "rule_00"}},
    {"class": "new", "name": "format", "key": null},
    {"class": "inherited", "name": "clippy api clippy::rule api/src/lib.rs", "key": {"kind": "lint", "package": "api", "code": "clippy::rule", "file": "api/src/lib.rs", "message": "<message>"}}
    ]}
    ```

    - `tree`, the tree the check ran on (section 3; the cache's
      `<tree>`), and `base`, section 2's base, or `null` without one;
    - `cached`, `true` on a cache hit alone; `verdict`, `passed`,
      `refused` or `broke`, as the summary's first line;
    - `counts`, the entries of each class, `broke` among them;
    - `comparison`, `changes`, or `tree-only` where `base` is `null`;
      `scope`, `light` for a delivery; a
      close's file has the form `goal-close-pre-pr 1`, `scope` `close`,
      and `goal_head`, `destination` and `requested_destination` after
      it (section 4.1);
    - `failures`, one entry for each failure the summary shows or would
      show with room, in its order: the new ones, then the flakes, then
      the inherited ones, then the check's own errors; a close's in the
      order its checks found them (section 4.1, *The record's order*).
      `class` is `new` (this delivery's, refusing), `flake` (section 5), `inherited` or
      `broke` (the check's own, with its error's first line as `detail`);
      `name` is the summary's name
      for it; `key` its structured key: a test's `{"kind": "test",
      "binary", "test"}`, a lint's `{"kind": "lint", "package", "code",
      "file", "message"}` (`code` and `file` empty where the compiler
      gave none), an exceeded count's `{"kind": "old-forms", "tree",
      "form", "count", "baseline"}`, its numbers as numbers, and `null`
      for any other failure (`format`, `build`,
      `check <name>`, an old-forms run's failure, citations), whose
      name says it whole.

    It holds no log: the summary keeps the logs that fit.
  - **A write that fails,** the path's lookup included, is named in the
    failures line and changes nothing else: the exit, the summary's
    other lines and the results file are as they would have been.
- **Its outcome,** one of three, so that `refused` always means the
  change was judged (`temper/docs/design/draft/archive/whose-red.md`, 3.1):
  - **refused** where any failure this delivery made is the candidate's:
    a compiler error, a lint, a test failure, an exceeded count, a
    format, citation, outward-name, budget or journey refusal, a helper
    built from the candidate's tree that fails to build; whatever else
    broke beside it, since a shown red stands;
  - **broke** where none is, and the check met an error of its own: an
    exception of its own code, at its start, in a check or at its end;
    a helper it couldn't run for its machine's reasons, one not found or
    not executable, one killed by a signal, or a tests run that ended
    outside its verdicts (one-process exiting other than 0 or 100, save
    a listing that failed to build, or leaving no `results.json` to
    read); or a checkout without what it needs to judge (section 1: no
    base reference, outside a git checkout, a close whose base is
    `HEAD`; at a close, main's counts it holds but can't judge by, or
    whose window its `HEAD` holds no commit of, or, holding none, no other
    goal's landing into main in `HEAD`, 4.1). The change was not judged;
  - **passed** otherwise, inherited failures and flakes included.
- **Its exit:** 0 passed; 1 refused or broke; and in close mode with
  `TEMPER_CLOSE_REFUSAL=3`, 3 refused and 2 broke (section 4.1). Broke,
  its last line on stderr is `pre-pr: broke: <error>`, its first error's
  first line, within 127 bytes and a newline, since a failed job keeps
  the last 128 bytes of the command's stderr as its reason. The line
  before it is `smith-check: not judged`, in every mode and on every way
  it breaks (an exception its top level catches, a checkout with no tree
  to judge), so a delivery's run is told the check didn't judge its
  tree, not that it refused it (smith's `domain/run-delivery.md`, 1.1). Each tests
  run's end line, the focused and the fuzzy, says `inherited` where each
  of its own failures was inherited or a flake.
- **The results file,** for temper (`temper/docs/design/domain/forge/reds.md`,
  5.5, its form): where the check found a marker `temper/reds-wait` of
  its form (section 5), after the summary, passed or refused, it writes
  `temper/check-results` at `git rev-parse --git-path
  temper/check-results`, through `temper/check-results.tmp` renamed:
  - `temper-check 1`, then `check <tree> <base> passed|refused`, `<base>`
    `-` without one;
  - for each entry of `temper/reds`, and of `temper/watch` beside it where the worker wrote one, of the same form under the header `temper-watch 1` (`temper/docs/design/domain/forge/reds.md`, 5.2), that the run selected: `passed <key>` or `failed <key>`, in key order. A watched key's failure is never inherited: it is the change's, or a flake where it passed when run again. A `- test`
    entry is selected where its test is in the focused or the fuzzy run's `results.json`:
    `passed` where its `outcome` is `passed`, `failed` where its
    failure is section 5's, inherited or not, and neither where it
    starved, was cancelled or went unobserved; an ignored test the run
    never selected is neither. A `- lint` entry is selected where its
    package is in the lints' set and clippy ended with no failure of the
    check itself: `failed` where an error has its key, `passed` where none
    does and no error without a lint code is in its package, which would
    hide its lints;
  - then each flake, `flake <key>`, its first run's log as the summary
    cuts it, each line `| <text>`, an empty one `|`.

  CPU warnings appear in the streamed run output. A cache hit writes no record, nor does a
  check that wrote no summary. A check that broke writes none, and
  removes one left there, since it judged nothing: a missing record
  reports nothing (`temper/docs/design/domain/forge/reds.md`, 5.6).

## 7. The passed-tree cache

`<git dir>/pre-pr-passed` holds `<tree> <base> <reds> <ledgers>` once every check
passed or was inherited: `<base>` is `-` without a base, `<reds>` the
SHA-256, in lowercase hexadecimal, of the bytes of `temper/reds` the run
read (section 5), or `-` where it read none, and `<ledgers>` `-` where
the check took no ledger (section 4, *Main's ledgers*), and otherwise the
SHA-256 of the text `default <D>\nfuzzy <F>\n`, `<D>` and `<F>` the
SHA-256 of the bytes of the ledger it took for that profile, or `-`. A
check of the same tree, on the same base, with the same reds and ledgers
prints `pre-pr: passed before (tree <tree>, base <base>, reds <reds>,
ledgers <ledgers>)` and exits 0 at once: within a hold the
base does not move, so a `finish` repeats its `deliver`'s pass, while a
red ended or recorded since changes the file and so the key, and a pass
under a red that has ended is never reused; a ledger replaced or newly
kept changes it too, and the delivery is judged again. A failure, an interruption or
a timeout never writes it. An earlier record of another shape, the
two- and three-field ones included, matches nothing. A cache hit observes nothing:
it writes no `temper/check-results` (section 6), so temper keeps what the
check's last pass reported. It does write the failures file (section 6),
saying so: `cached` `true`, `verdict` `passed`, the tree and base it
reused, zero counts and no failures, since it observed none; after its
line it prints `failures: a cached pass, none observed; in
target/temper/pre-pr-light-failures.json`, or `…; not written to
target/temper/pre-pr-light-failures.json: <error>` as the summary's failures
line does.
The record holds the last pass alone, so a hit is always of the last
tree that passed here.

## 8. Time

- No `cargo clean` and no whole-workspace run: the sets are what the
  delivery changed, their direct dependents and the repository step, on
  the checkout's warm target directory.
- **What the repository step and the fuzzy run cost** every delivery
  that selects a set: a docs-only one, which ran citations alone, builds
  and runs the step with the focused profile, whose fuzzy profile selects
  none of its tests (`tools/repository-step/design.md`, 5), and a
  code delivery adds the fuzzy run of its tests' set. That is the price
  of catching before the push what the landing's gate would catch after
  it (the user, 2026-11-15). Their seconds are on each run's end line; the
  change that brought them measured them on its own delivery and said so
  in its description. They count against the checks' deadline as every
  check does (below).
- **A prose-only delivery builds nothing** (section 3): in a checkout
  with no `target/`, the boundary tests were a cold compile,
  and a goal delivering only status files ran past the checks' deadline
  three times (`temper/docs/design/draft/archive/small-fixes-1116.md`, 3). It
  costs citations and the outward text check, which reads each tracked
  file once, a few seconds on this repository and no cargo.
- **What main's ledgers cost** a delivery whose builder keeps them: each
  run's new and flagged tests run alone after its suite, each in a
  process of its own beside its binary's empty one, and twice more each
  where the first passes its limit (`tools/tiers/references.md`, 3 and
  4), within the profile's
  `global-timeout`; and a pass
  reused only under the ledgers it was judged by, which the runner
  replaces after each landing on main (section 7).
- **No build or test at the base.** A lint, test or build failure goes
  back to the delivery at once, judged against the goal's reds alone
  (section 5): a failing delivery takes no longer than a passing one. The
  base's worktree is made only for an exceeded count, holds no build, and
  is kept for the next.
- What a check took is the run's: smith tells its host when checks start,
  with their deadline, and when they end (smith/docs/design/domain/run-delivery.md, 1.1), and the check
  prints each check's seconds. The checks' deadline is the deployment's
  `check_timeout`, which the owner sets separately. It counts the time the
  check holds its build places alone: a wait its hold says it makes for
  them is told to smith and left out (`design.md`, section 4, *The hold*), so a check
  queued behind other workspaces' builds is not refused for their time.

## 9. Testing

### 9.1 The worker entry point

Offline acceptance runs invoke `.temper/hooks/deliver` in a prepared workspace with
its real local pin. A fixable formatting error is corrected before publication. A clean import
from a merged branch stays untouched across publication and finish. A Rust
parse error refuses delivery without applying a partial formatting patch.
A formatted Rust
change with a failing assertion must pass the light checks without a build,
then fail focused testing at goal close even if settlement changes no files.
The target is two minutes on a typical warm delivery.

### 9.2 The driver's unit tests

Run `python3 -I -B tools/pre-pr/test_pre_pr.py`. The suite uses recording
fakes and a scratch Git repository for close budgets. It checks target
selection, checkout and receipt identity, refusals and the Gate decision.
The target for the entire suite is ten seconds.

## 10. Later

- **Inputs read by tests** (`.config/gate/read-by-tests.txt`) outside
  workspace packages whose lines name no path reader still map to no
  package: they select the code set, but no lint or test package. The
  landing's CI runs their readers.
- **What no package owns** (the root manifest and lock, a tree's
  `clippy.toml`, `.config/nextest.toml`) selects the code set but no lint
  or test package; the landing's CI checks its consumers.
- **The gate's other checks** (wasm32 clippy, the lint profiles) stay the
  landing's.
- **A test that cannot yet share its binary's process** fails every
  delivery whose tests' set holds its package, with the alone label
  (section 4). Its repair is its own tree's; until then the stopgap is the
  `process-of-its-own` test group (`tools/tiers/design.md`, 11.3), an
  override in `.config/nextest.toml` saying why beside it.
- **What a merge's two sides make together.** A merge selects what it
  changes against both parents (section 3). Where the base is the
  merge's first parent (a repair, a resolution, a merge job: section 2),
  a package of either side that the other side's change breaks, with no
  path changed against both, is selected by neither and left to the
  landing's gate, which runs every package. A change that merged its
  landing branch's newer tip still selects its own packages, which the
  tests then run in the merged tree.
