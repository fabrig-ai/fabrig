# own-files: execution

The goals that carry [own-files.md](own-files.md) into the design and the code, in two milestones. The first milestone's goals started on the user's approval of 2026-11-29, the second's on the user's approval of 2026-11-30. Both are done. Each goal is a bug fix in size: moves, exports and checks that already exist, run where they belong, with no check or step longer than today.

## 1. The goals

### 1.1 The first milestone: the 17 lines

| Goal | Draft parts | Needs | State |
|---|---|---|---|
| O1, the repository step and the guard: fabrig-boundary checks the real repository as one program on every gate and delivery check, its rules tested on fixtures in its package; jig-boundary's tree checks, hearth's decoder sweep inventory, temper-client-world's manifest scan and the journeys tool's committed journeys and QA setups checks join it; the guard of [own-files.md](own-files.md), section 5, with each package's count as it stands (`tools/repository-step/design.md`) | 3.1, 4, 5 | none | done |
| O2, skein's shared test code: `codec-memory.rs` a test-support crate its 13 users depend on; the process fixture a library with a one-line binary in each user; skein-oauth's drift check beside its generated code and schema | 3.4, 3.5 | none | done |
| O3, temper's files with their owners: help pages and the reference example into temper-docs; story A's recording into temper-playground; the exports of 3.3; the journeys tests run the binary, the wrappers go; temper-box-machine reads its own manifest | 3.2, 3.3, 3.6, 3.7 | none | done |
| O4, hearth's goldens: render-world's goldens and the shared test repository into `hearth-test-render`, or exported, the builder world depending on them | 3.2 | none | done |
| O5, the CLI references beside their tables, in every tree, temper-qa-tool's among them, and `cli.md`, section 8, with them; `common-env.md` as the draft's open question settles ([own-files.md](own-files.md), section 10) | 3.5 | none | done |
| O6, the lists: `always.txt` deleted; the entries of `read-by-tests.txt` and `fixture-readers.toml` its lines needed go; `.config/gate/README.md` and `tools/pre-pr/design.md`, 3, with them | 6 | O1 to O5 | done |

### 1.2 The second milestone: every other read

One goal per tree, each taking its tree's reads from the survey of 2026-11-29 and the guard's counts, by the fixes of [own-files.md](own-files.md), section 3, until the tree's counts are zero and its run-time reads are gone, with the lists' entries they needed: hearth (33 sites or groups, 8 packages), jig (93, 20), skein (64, 28), smith (105, 12) and temper (338, 56, which may split by area). It needs the first milestone. Done, 2026-11-30: one goal each for hearth, jig, skein and smith, and temper's split in two, its crates and its worlds and kits. The guard counts one read, a recorded departure, and what the goals left is in [own-files.status.md](own-files.status.md).

### 1.3 Later: the box's dependency rule

One goal, on the user's approval of 2026-11-30, for what [own-files.md](own-files.md), section 9, held for later: temper-box-machine's rule that the box depends on no temper crate but the setup joins the repository step's `temper` family, over the dependency graph that `cargo metadata` gives, and the box's manifest scan goes (`tools/repository-step/design.md`, 3). It needs the first milestone. Done.

## 2. Order

- **O1 first:** the guard holds the line from then on, while the other goals bring its counts down.
- **O2 to O5 side by side,** after O1: their files are apart, each in its own tree or area. **O6** last in its milestone.
- **The second milestone's goals side by side,** after the first.
- **Acceptance for each:** focused and fuzzy suites only, with the moved files' citations whole; slow tiers compiled, not run. The guard refuses a change raising a package's count, on a fixture, and each goal ends with its packages' counts lower, the second milestone's at zero.
