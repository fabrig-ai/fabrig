# settle-while-stacking: status

2026-12-01. Where the design lags or departs from [settle-while-stacking.md](settle-while-stacking.md).

- **Design lags:**
  - 4 and 5:
    - `../domain/worker/jobs.md`, section 2 (kind 1) and `../domain/landing-prepare.md`, 1.1 and 1.2 skip a member that conflicts, giving it no prefix and running no hook.
    - `../protocol/hooks.md`, 2.1, 4.2 and 4.3 and `../protocol/tooling.md`, 4.1 and 4.3 run `pre-merge` and `merge` in a merge job alone.
    - `../domain/landing.md`, section 3 and 4.3 send every member that conflicts while stacking to a resolution or to wait.
    - `../domain/landing-prepare.md`, 1.2 takes a prefix recovered without a report as merged clean.
  - 6: kind 1's deadline is the small profile's 10 minutes (`../domain/worker/jobs.md`, section 2; `../protocol/configuration/engine.md`, *Prepare under `turn`*), and its result names no settlement and no reason a conflict was left.
  - 7: `../domain/landing-history.md`, 2.2 has no `settled` event, and its `conflict` gives no reason a hook left it.
- **Design departs:** 3: on a failure the image rule puts the directory back from a copy of it taken before the run, not from the index with `git checkout -m` (`tools/merge/README.md`), because git remakes a conflicted file from the index only where both sides' stages are there, so a file one side deleted would not come back, and it labels the markers `ours` and `theirs` where the merge named its commits; the copy puts back exactly what the merge left, and the index is untouched either way. Decided by the goal that built it, 2026-12-01, as keeping the draft's "puts the conflict back as it found it".
- **Open:** none.
