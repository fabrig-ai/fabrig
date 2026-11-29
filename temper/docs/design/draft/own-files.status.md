# own-files: status

2026-11-29. Where the design and the code lag or depart from [own-files.md](own-files.md).

- **Design lags:**
  - 3.5: `skein/docs/foundation/cli.md`, section 8, puts the CLI references under `<tree>/docs/design/cli/`.
  - 6: `.config/gate/README.md` describes `.config/gate/always.txt`, and `tools/pre-pr/design.md`, 3, its unprefixed lines as the full check's boundary packages.
- **Design departs:**
  - 3.1: hearth's decoder sweep inventory keeps its rules and their fixture tests in fabrig-boundary, not in hearth-render-world, since linking the render world into the repository step would build it in every check that runs the step and make a package outside hearth name it (`AGENTS.md`, 1). The goal's designer decided it, 2026-11-29 (`tools/repository-step/design.md`, 3).
  - 3.2: story A's description is temper-playground-page's, beside the frame that shows it, and not read through temper-playground's export: the page links no world, and depending on temper-playground would compile the playground again in each playground bundle's build (`../playground.md`, 5.1). The requester's choice, 2026-11-29.
  - 3.3: temper-client-view-words' and temper-client-view's checks of `temper.css` are temper-client-shell-web's tests, beside the file, and not reads of an export: the shell depends on both, so their depending on it would close a cycle and lengthen their checks. The requester's choice, 2026-11-29.
  - 3.3: temper-client-bundle's build script still passes the web shell's stylesheets, loading files and `files/` to the bundler by path. An export reaches a build script only through a build-dependency, which would compile the shell at every build of temper, and the bundle's tests read none of these files (`../client/web/bundle.md`, 1). The requester's choice, 2026-11-29.
  - 4: the repository step is fabrig-boundary's test program `repository`, which `tools/tiers/one-process` runs with the focused suite, charged to no budget layer, so that the gate's runner, outside this repository, changes nothing. That was the milestone's choice, 2026-11-29. Of the delivery checks, it runs in the close's, since the ordinary delivery check builds nothing (`tools/repository-step/design.md`, 5).
  - 5: a count that falls is refused until its line is lowered, where the old-forms counts pass a fall and suggest `--write`. A passing test's output reaches no one, so an unwritten fall would let a later change raise the count unseen (`tools/repository-step/design.md`, 4). The goal's designer decided it, 2026-11-29.
- **Not yet:**
  - 2, 3.2's hearth part, 3.4, 3.5 and 6: the fixes of the milestone's goals O2, O4, O5 and O6 are unbuilt, and `.config/gate/always.txt` still lists 17 lines. The guard counts the reads it can see in `tests/boundary/reads-outside.txt`, and the survey of 2026-11-29 counts 674 reads across packages in 125 packages.
  - 3.3: temper-engine-service-component's test still embeds temper-playground-page's `playground/headers`, left for the second milestone. The file is the output of the component's policy, so by 3.5 it belongs beside that policy, in temper-engine-service-component, with a drift check there, and the page or the bundle takes it from the component. The requester's choice, 2026-11-29.
- **Open:** 10: `common-env.md`'s place; run-time reads the guard can't see.
