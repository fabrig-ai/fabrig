# The repository step

## Purpose

One program checks the repository's own rules over the real repository: fabrig-boundary's test
program `repository`. Each rule's code lives in a library and is tested on small fixtures in the
package that owns it; only the step reads the real tree. It serves every gate and close check that
selects packages, and whoever changes a rule. How it is run and what callers read of it is
[`cli.md`](cli.md).

## Ideas

- **Families:** the program is one module per family of checks under
  `tests/boundary/tests/repository/`. A fabrig-boundary family is named for the file holding its
  rule's fixture tests (`tests/boundary/tests/FAMILY.rs`); a family that joined from another
  package is named for that package (`jig`, `temper`, `hearth`, `smith`, `github`). Each test kept
  the name, assertions and messages of the test it was.
- **The rule and the check:** a rule is a function of its owning library (fabrig-boundary's, or
  jig-boundary's for jig's tree checks), callable from its fixture tests and from the step. A check
  of the real tree runs only in the step. A few families have no fixture test yet
  (configuration, the journey walk, the profiles, the lints, the merge list).
- **One snapshot:** the step reads the repository once per process through
  `fabrig_boundary::snapshot::Snapshot`: the tracked paths (`git ls-files`), each file's bytes and
  text, each path as Git stores it (a symlink's link text kept apart), and one workspace-only
  `cargo metadata --no-deps`. Each is loaded lazily, kept for the process's life, errors included.
- **Scans, not parses:** rules match with prefilters and matchers (`memchr`, `aho-corasick`) and
  parse with `syn` only the files a byte prefilter keeps. A prefilter skips only a file where the
  scan could find nothing, and has a fixture test that its verdicts equal the unfiltered scan's.
  Module trees are read once per process through one shared reader (`fabrig_boundary::Trees`).
- **The guard:** the `reads` family counts each package's reads outside its own directory that code
  can see: embeds (`include_str!`, `include_bytes!`, `include!`), manifest target paths, and run-time
  paths built from `CARGO_MANIFEST_DIR`. It reads tokens, so comments and string literals hold no
  read; a macro body does. A read belongs to the package whose directory most closely holds the
  file; a Rust file outside every package counts on its own, under its path.
- **The counts file:** `tests/boundary/reads-outside.txt`, `#` comment lines then `KEY COUNT` per
  package or loose file with a count above zero, sorted by key. Each count must equal its line.

## Invariants

- Every rule reads through the snapshot: no `git ls-files`, workspace-only metadata or file read of
  its own. A read by name fails as the read it replaced failed, with the same words.
- What keeps its own reads: the three history tests at the landing's base; the feature rule's
  per-platform `cargo metadata` and `cargo tree`; the deployment binaries' `cargo tree` closures;
  the `lints` family's Python programs; and a fixture with its own root, which builds its own
  snapshot.
- The step links no product crate: of the workspace's members, fabrig-boundary depends on exactly
  `jig-boundary`, `skein-codec`, `skein-codegen`, `skein-scratch` and `skein-shell`;
  `direction::the_step_links_no_product_crate` refuses any other. A rule that needs product code
  is a test of the package whose code it calls, keeping its name and assertions, and runs where a
  change to its inputs selects it.
- A guard count only falls: above its line (or with no line) it is refused, listing every read
  as `FILE:LINE: PATH`; below its line it is refused until the line is lowered or removed, so a
  fall can't be spent again unseen. A line with no reads behind it, or a malformed or unsorted
  line, is refused. fabrig-boundary itself is never counted.
- jig's rules take jig-boundary's own input, never a fabrig-boundary type: jig names neither
  fabrig-boundary nor anything above skein and smith. The step hands it the files from the
  snapshot.
- A prose input a check compares is declared in `.config/gate/read-by-tests.txt`, so that a change
  to it alone runs the step (the journeys and the like). smith's benchmark manifests and GitHub's
  fact list (`skein/tests/forge/github/fact-names.txt`) are code inputs and need no line.

## Edges

- **Reads:** the whole tracked tree, since it is the repository's check; among the files it
  compares, `tools/merge/codecs.txt`, `tools/tiers/*.toml`, `tools/outward/names.txt`,
  `.config/nextest.toml`, `.cargo/config.toml` and smith's benchmark manifests.
- **Runs it:** `tools/tiers/one-process`, beside the focused suite's programs, placed in the
  `repository-step` layer, charged to no budget layer and to no published count; the summary gives
  its CPU and wall on a line of its own. The gate adds `-p fabrig-boundary` to every selection; the
  close adds the step's program alone, less the three history tests (`tools/pre-pr/workspace.py`'s
  `LANDED_CASES`). The fuzzy profile selects none of it; the ordinary delivery check builds nothing
  and doesn't run it.
- **Reads of it:** the pre-push check gives its build-free outward scan's failure the key of the
  step's outward test; tiers' CPU summary and one-process name its binary and layer.
- **The crate rules:** sizes, shared test code, codecs, features and generated tests are families
  here; their rules are mapped in [`tools/crates/README.md`](../crates/README.md).

## Decisions

- One program over the real tree rather than each package's tests reading it: a package reads only
  its own files and its dependencies' exports, so the step is the one check that reads the whole
  repository, and no list selects extra packages.
- No product crate linked: an edit to a product crate rebuilds no step (one line in a temper
  component once rebuilt it in 6 to 9 s).
- Rules that called product code moved to their owners' tests rather than staying here.
- hearth's decoder sweep inventory, smith's benchmark guards and GitHub's fact names are rules of
  fabrig-boundary's library: linking hearth's render world, smith's bench harness or the hosted
  GitHub fake would build them in every check that runs the step.
- One snapshot and scans over each rule's own reads and parses: the same rules went from about
  50 s to under 10 s with byte-identical findings.
- The guard refuses a fall until it is written, where old-form counts pass one: nobody reads a
  passing test's output.
- fabrig-boundary and its scanning crates build at `opt-level = 3` in the development profile.
- No timing test: the run's summary line shows the step's cost.

## In the code

- `tests/boundary/tests/repository/main.rs` and its family modules; `support.rs` holds the
  process's snapshot and tree reader.
- `fabrig_boundary::snapshot` (the snapshot), `fabrig_boundary::reads` (the guard),
  `fabrig_boundary::direction` (the step's kit), and one library module per rule.
- `jig_boundary::repository` for jig's tree checks.

## Contracts

- [`cli.md`](cli.md): how the step is run, its names and the guard's messages.
- `tests/boundary/reads-outside.txt`: the guard's counts.

## Open questions

- The guard can't see a path built at run time from parts the code doesn't spell, a walk of a
  tree, or a `#[path]` module that leaves its package: those stay the reviewer's.
