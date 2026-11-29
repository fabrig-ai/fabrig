# own-files: status

2026-11-29. Where the design and the code lag or depart from [own-files.md](own-files.md).

- **Design lags:**
  - 3.5: `skein/docs/foundation/cli.md`, section 8, puts the CLI references under `<tree>/docs/design/cli/`.
  - 6: `.config/gate/README.md` describes `.config/gate/always.txt`, and `tools/pre-pr/design.md`, 3, its unprefixed lines as the full check's boundary packages.
- **Design departs:**
  - 3.1: hearth's decoder sweep inventory keeps its rules and their fixture tests in fabrig-boundary, not in hearth-render-world, since linking the render world into the repository step would build it in every check that runs the step and make a package outside hearth name it (`AGENTS.md`, 1). The goal's designer decided it, 2026-11-29 (`tools/repository-step/design.md`, 3).
  - 4: the repository step is fabrig-boundary's test program `repository`, which `tools/tiers/one-process` runs with the focused suite, charged to no budget layer, so that the gate's runner, outside this repository, changes nothing. That was the milestone's choice, 2026-11-29. Of the delivery checks, it runs in the close's, since the ordinary delivery check builds nothing (`tools/repository-step/design.md`, 5).
  - 5: a count that falls is refused until its line is lowered, where the old-forms counts pass a fall and suggest `--write`. A passing test's output reaches no one, so an unwritten fall would let a later change raise the count unseen (`tools/repository-step/design.md`, 4). The goal's designer decided it, 2026-11-29.
- **Not yet:** 2, 3.2 to 3.7 and 6: every fix of section 3 is unbuilt but 3.1's and skein's part of 3.4 and 3.5 (its codec memory harness and process fixture are crates, and skein-oauth's drift check runs in its codec crate beside its schema), and `.config/gate/always.txt` still lists 17 lines. The guard counts the reads it can see in `tests/boundary/reads-outside.txt`, and the survey of 2026-11-29 counts 674 reads across packages in 125 packages.
- **Open:** 10: `common-env.md`'s place; run-time reads the guard can't see.
