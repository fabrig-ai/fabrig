# Own files: a test reads only what its package owns

Draft, 2026-11-29, from a session with the user that day, going through `.config/gate/always.txt` one line at a time. Its 17 lines name packages whose tests read other packages' files by path, so a check that selects by package runs them for every change. The user's aim: "we get to a point where we don't have any offender, because we do things differently and it becomes unneeded", with no check or development step longer or more complicated than today.

## 1. In one page

- **The rule** (section 2): a package's tests, code, build script and manifest read only files in the package's own directory, or what a package it depends on exports through its Rust API. Never another package's files by path, nor files outside every package, `docs/` and loose files included.
- **Then the dependency graph is the whole truth** (section 6): what a change can break is what depends on what it touched. A goal's delivery check, which selects by package (`tools/pre-pr/design.md`, 3), and the gate, which selects by tree, are both right as they stand. `.config/gate/always.txt` is deleted, and so are the entries of `.config/gate/read-by-tests.txt` and `.config/fixture-readers.toml` that exist only for reads across packages.
- **Six kinds of read, six fixes** (section 3): a check of the repository's own content joins the repository step; a file a crate compiles in or tests lives in that crate; a file another crate needs is exported by its owner; shared test code is a crate, never a loose or borrowed file; generated output lives beside its source and is checked there; a test runs the program it tests, not a wrapper around it. Some lines are simply stale.
- **One repository step** (section 4): fabrig-boundary becomes a program that checks the real repository on every gate and every delivery check, as it already runs on every one today through `always.txt`. The other checks of repository content join it. Each check's rules are tested on small fixtures inside its own package.
- **A guard keeps it so** (section 5): the repository step refuses an embed or a manifest path that leaves its package.
- **Most reads are on no list** (section 7): a survey on 2026-11-29 found 674 sites or groups of reads across packages, in 125 packages: 330 embeds, 140 run-time reads, 13 borrowed sources, 94 generated-file checks, 38 loose shared files and 59 walks of a tree. `always.txt`'s 17 lines are a small part; the rest are hidden inputs today, which no selection reruns.
- **No check gets longer.** Most get shorter: a typical delivery check stops building the always-selected test programs, about two thirds of what it builds today.

## 2. The rule

- **A package reads its own directory.** The directory holding its `Cargo.toml` and everything beneath it, at compile time (`include_str!`, `include_bytes!`, `include!`, a `[[bin]]`, `[lib]` or `[[test]]` `path`) and at run time (a path built from `CARGO_MANIFEST_DIR`, the tree's or repository's root, or `../` segments).
- **What another package owns comes through its API.** The owner exports it, a `pub const` holding an embed of its own file or a function reading it, and the reader depends on the owner. Cargo then knows the dependency, and so does every selection built on Cargo's graph.
- **Files outside every package belong to one.** A file a package compiles in or tests moves into that package, or into whichever package owns what it describes. Design documents that people read stay under `docs/design/`, and no test reads them; a test that compared code with a design document's text is a repository check (section 4).
- **Scratch is the test's own.** Reading what a test wrote, or a fake tree it built, is not a read across packages.

## 3. The kinds and their fixes

### 3.1 A check of the repository's content joins the repository step

A test whose input is a whole tree, or the whole repository, can't be selected by package: nothing depends on a checker. jig-boundary's crate-graph, kit, vocabulary, client-name and attribute rules over all of `jig/`; fabrig-boundary's rules over the repository; the decoder sweep inventory in hearth-render-world, which walks every hearth world's fuzzy sweeps and every `hearth-protocol-*` crate; the journeys tool's check of the committed journeys under `temper/docs/design/client/{web,tui}/journeys` and of QA's setups under `temper/crates/temper-qa-tool/setups`, with the setups design document's recipe block. Each keeps its rules in its package, tested on fixtures there, and checking the real repository runs in the repository step (section 4).

### 3.2 A file a crate compiles in or tests lives in the crate

- temper's help pages, `temper/docs/help/`, which temper-docs compiles into the product, move into temper-docs, with the reference example, `temper/docs/examples/reference/`. temper-docs exports the example, which temper-box-shell embeds today.
- Story A's recording, `temper/tests/playground/tests/fixtures/story-a.log`, moves next to story A in temper-playground and is exported with the story's other data. temper-playground-world and `temper/tests/one-process` use the export.
- hearth-render-world's goldens, which hearth-builder-world reads by path, move into `hearth/testing/hearth-test-render`, or render-world exports them, and the builder world depends on them. The shared test repository under `hearth/testing` likewise.
- A corpus outside every package that a kit serves at run time moves into that kit: hearth's mirror pin and universe into its mirror kit, its recordings into `hearth-recordings`. A key or certificate fixture is exported by the kit that owns it, skein's TLS root by its TLS world.
- Moves keep their citations whole through `tools/citations/move.py`.

### 3.3 A file another crate needs is exported by its owner

temper-client-shell-web exports its `temper.css`, which temper-client-view-words embeds today; temper-engine-service-stock its review text and temper-client-shell-terminal its golden, which temper-box-kit embeds; temper-client-journeys-tool keeps its `look_git_lists.tsv` and the test that reads it. temper-playground-serve-tool tests its handling of a headers file on a fixture of its own, and the playground page's `headers`, the output of temper-engine-service-component's policy, lie beside that policy in the component (3.5), which checks them against the policy and the serve tool's format, depending on the serve tool for that test; the playground's bundle script takes them from there.

### 3.4 Shared test code is a crate

A loose file, a `#[path]` module borrowed from another package, or a target built from another package's source is shared code without a home.

- `skein/testing/codec-memory.rs`, a loose file that 14 test programs paste in with `include!` across skein, jig, smith and temper, becomes a small test-support crate, or part of an existing one, exporting its helpers and macros. Its users depend on it, so a change to it runs them.
- The process fixture, `skein/tests/conformance/real/src/bin/process_fixture.rs`, which skein-world-tests and skein-io-world build as binaries of their own by `path`, becomes a library with `pub fn main()`. Each package that needs the program keeps a one-line binary in its own directory calling it.
- A borrowed module, such as jig's core kit taking `jig/tests/core/src/fixtures/deadlines.rs` or the ops example's test support, moves to the package both depend on, and is exported from it. Jig's `jig/tests/client-values.rs`, `codec-families.rs` and `jig/testing/codec-drift.rs` become one test-support crate.

### 3.5 Generated output lives beside its source

- **CLI references** (the user's choice, which changes `skein/docs/foundation/cli.md`, section 8): each binary's `<binary>-args.md` and `<binary>-env.md` move from `<tree>/docs/design/cli/` to its own crate, next to the table they're generated from, and its test checks them there. `test-env.md` moves into the crate holding the tree's test table. Design documents cite them at their new paths. `common-env.md` is section 10's.
- **Generated code:** a drift check runs in the crate holding the generated file, with the source it's generated from beside it. skein-oauth-world's check of `skein/crates/skein-oauth-codec/src/generated/oauth.rs` is the first; if the schema's crate and the codec crate would depend on each other, the schema moves into the codec crate.

### 3.6 A test runs the program it tests

temper-client-journeys' tests ran `temper/scripts/journey-pages.sh` and `look-refresh.sh`, two-line `cargo run` wrappers, from the repository's root. They run the binary's `writer` and `look-refresh` directly, through Cargo's `CARGO_BIN_EXE_` path, and the wrappers go: the documents that named them give the `cargo run -p temper-client-journeys --` command.

### 3.7 Stale lines

temper-client-world, temper-stage-one-tool and temper-qa-tool read nothing outside their packages: their lines go with no other change. temper-box-machine walked all of temper only to find its own `Cargo.toml`: it reads its own manifest, and drops its dependency on jig-boundary.

## 4. The repository step

- **fabrig-boundary becomes the step:** one program that checks the real repository, run whole on every gate and every delivery check, after the build and beside the lints. Its rules stay tested on fixtures inside its package, selected as any package's tests are.
- **What joins it:** jig-boundary's tree checks, the decoder sweep inventory, the committed journeys' and QA setups' checks, and the guard (section 5). One step, in one place.
- **Its cost** is today's, since `always.txt` already runs fabrig-boundary and jig-boundary on every change. The checks that move in from other packages are text and manifest reads.

## 5. The guard

The repository step counts each package's `include_str!`, `include_bytes!` and `include!` paths, manifest `path`s other than path dependencies, and literal paths built from `CARGO_MANIFEST_DIR`, that resolve outside the package, and refuses a change that raises a package's count, naming the file, the line and the path. The counts live in one file and may only fall, as the old-forms counts do (`DESIGN.md`, 5), so the guard lands first and holds the line while the fixes bring each count to zero; at zero, the package gets no new one. Repository checks themselves are the exception: they read the repository by design, and run whole. The guard holds the rule where code can see it. A read built at run time from parts it can't see stays the reviewer's, with the survey's list of them.

## 6. Selection afterwards

- `.config/gate/always.txt` is deleted, with its description in `.config/gate/README.md`.
- `.config/gate/read-by-tests.txt` loses the entries kept for files a test read across packages: the CLI references' globs, `temper/docs/help/**`, `temper/docs/examples/**` and the setups' entries. What stays is a full run for inputs no package owns, such as the toolchain.
- `.config/fixture-readers.toml` keeps its in-package entries, which say which tests read a fixture, and loses the ones a read across packages needed.
- The delivery check's and the gate's selection rules don't change: with every read inside its package, selecting by package or by tree is right.

## 7. The lines, one by one

| Line | Its read | Fix |
|---|---|---|
| jig-boundary | all of `jig/` | 3.1 |
| temper-box-machine | all of temper's manifests, to find its own | 3.7 |
| temper-client-world | nothing | 3.7, and 3.3 for the embeds it stood in for |
| temper-docs | `temper/docs/help/`, `temper/docs/examples/reference/` | 3.2 |
| temper-client-journeys | `temper/scripts/` wrappers, the tool's tsv | 3.6, 3.3 |
| temper-client-journeys-tool | committed journeys, QA setups | 3.1 |
| temper-stage-one-tool | nothing | 3.7 |
| temper-playground | story A's recording | 3.2 |
| temper-playground-serve-tool | the page's `headers`; its CLI reference | 3.3, 3.5 |
| temper-qa-tool | nothing | 3.7 |
| skein-oauth-world | `codec-memory.rs`; the codec's generated code | 3.4, 3.5 |
| skein-world-tests, skein-io-world | the process fixture's source | 3.4 |
| fabrig-boundary, both lines | the repository | 4 |
| hearth-render-world | all of hearth's worlds and protocol crates | 3.1 |
| hearth-builder-world | render-world's goldens | 3.2 |

The survey corrected two lines: temper-client-world's `tests/suite/names.rs` scans the real manifests, a repository check (3.1), and temper-qa-tool's `tests/suite/reference.rs` checks its committed CLI references (3.5). Every other read it found is on no line (section 1).

## 8. What this changes elsewhere

- `skein/docs/foundation/cli.md`, section 8: the references' place, by the user's choice (3.5).
- `.config/gate/README.md`: `always.txt` and the selection's lists (section 6).
- `tools/pre-pr/design.md`, 3: the full check's boundary packages, which the list's unprefixed lines were.

## 9. Later

- temper-box-machine's rule that the box depends on no temper crate but the setup could join the repository step's dependency rules, beside jig-boundary's.
- The journeys tool finds its checkout at run time, `git rev-parse --show-toplevel` for one, rather than by paths fixed when it is compiled.
- A read built at run time could be held by the kernel, a read-only limit around each test program (Landlock on Linux), once section 5's guard has run a while.

## 10. Open questions

- **`common-env.md`:** each binary's own `-env.md` lists every variable it reads, shared ones included, or a crate that already knows all of a tree's tables generates the shared page.
- **Run-time reads the guard can't see:** 140 run-time reads and 59 walks, by the survey. Each goal of the second milestone takes its tree's from the survey, and the reviewer holds new ones until the kernel limit of section 9.
