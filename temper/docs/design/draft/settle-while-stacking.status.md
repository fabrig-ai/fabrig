# settle-while-stacking: status

2026-12-01. Where the design lags or departs from [settle-while-stacking.md](settle-while-stacking.md).

- **Design lags:**
  - 6: `../protocol/wires.md`, 8 and `../protocol/configuration/engine.md`, *Prepare under `turn`* don't yet say how the engine declares kind 1's longer deadline, or which workers it places a prepare job on while the fleet mixes builds.
- **Design departs:** 3: on a failure the image rule puts the directory back from a copy of it taken before the run, not from the index with `git checkout -m` (`tools/merge/README.md`), because git remakes a conflicted file from the index only where both sides' stages are there, so a file one side deleted would not come back, and it labels the markers `ours` and `theirs` where the merge named its commits; the copy puts back exactly what the merge left, and the index is untouched either way. Decided by the goal that built it, 2026-12-01, as keeping the draft's "puts the conflict back as it found it".
- **Open:** 6, *Mixed builds*: whether a worker of the build before takes no prepare job until it restarts, as with the merge and close kinds, or runs it in 10 minutes without hooks through a new rule of jig's, since the engine fixes a job's deadline before it places it; asked of the user, 2026-12-01.
